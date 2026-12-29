# What a Sugu caller can know from a signature

**Recommendation for [#14](https://github.com/mia-cx/sugu/issues/14).** Give
the callee an independent value, a read borrow or an exclusive mutable borrow.
Return only owned values. Make pixel buffers and resources move-only, even
inside other types. Require `move` when handing over a named owner. Reclaim
replaced storage during the edit that replaces it.

This is a proposal for [Ditherette](https://github.com/mia-cx/sugu/issues/11).
The [embedding prototype](../embedding.md#api) already returns owned strings.
The [scalar alpha](../alpha.md#not-in-this-alpha) lacks borrows and resources.
The comparisons below are from primary sources. The Sugu rules, examples and
expected results are design judgments, with no safety proof or measurements yet.

## The entire safe interface

```sugu
fn normalize(settings: Settings) -> Settings
fn compress(tile: Pixels) -> Result<EncodedTile, EncodeError>
fn histogram(tile: &Pixels) -> Histogram
fn invert(tile: &mut Pixels)

let tuned = normalize(settings)
let encoded = compress(move tile)
let bins = histogram(&other)
invert(&mut other)
```

| Declaration | Caller rule | What the callee can do |
| --- | --- | --- |
| `x: T` | Supply a fresh value, a snapshot of a copyable place `x`, or `move x` | Own, mutate locally, store, return or destroy the value. |
| `x: &T` | Pass `&place` | Read for this call. Copy out copyable data. |
| `x: &mut T` | Pass `&mut place` | Read, write or replace exclusively for this call. Leave the slot initialized. |
| `-> T` | Receive one owned value | Return a fresh value, a copyable snapshot or an explicit transfer. The rule includes every payload of `Option` and `Result`. |
| No result clause | Receive nothing | Finish or use a bare `return`. |

A **place** is storage such as `doc`, `doc.tiles` or `doc.tiles[i]`. A signature
includes the public properties of its types. The text `compress(tile: Pixels)`
alone cannot tell you whether `Pixels` copies. Publish that fact once on the
type. The argument expression says which owner supplied the value. A signature
gives the maximum access. Separate effect declarations bound permitted I/O.
Neither tells the caller the actual writes, allocations or calls made on a path.

**Copyable by default.** Scalars, strings and plain data copy independently,
as if eagerly and recursively. A value argument can therefore cost the size
of the entire selected value. A read borrow avoids that snapshot. The compiler
can elide a copy at a proven last use. A later read can change that optimization.
It cannot change the ownership contract.

**Move-only by declaration or containment.** Give an opaque buffer type such
as `Pixels` a public move-only declaration (proposed spelling `move struct`).
Keep its backing private. Expose pixel access, never a copyable array field.
Files, foreign handles and types with cleanup are move-only. A field, variant,
container element or owned callback environment of move-only type makes the
whole type move-only, even an empty `Array<Pixels>` or the other branch of a
`Result`. Generic code needs a published copyability constraint to copy `T`.
Otherwise it can borrow or transfer. Copyability says nothing about whether a
device handle can cross threads.

```sugu
fn forward(tile: Pixels) -> Pixels { return move tile }
let b = forward(move a)
let c = forward(pixels#blank())
let d = b                         // rejected, b owns a buffer
let e = try pixels#duplicate(&b)  // deliberate allocation, b stays usable
```

Use the same value rule for assignment, construction and return.
`move` consumes an initialized, unborrowed whole local or owned parameter at
evaluation, even if a later argument fails. Reassignment restores it. Reject
partial moves and moving out of a borrow or index. Use `replace(&mut slot, move next)`
to install a new value and receive the old owner in one operation, or `swap`
to exchange two disjoint slots. This matters for permissions. A mutable borrow
can hand out the **old value** by replacing it. It can never hand out the
**borrow**. Give a plugin scratch pixels if it must never own the original.

An owned result can itself be consumed. For example, `try move encoded`
takes the success payload or transfers the error to the caller. A plain
`match` borrows its bindings. For a container, use an operation such as
`history#pop(&mut history)` that returns an owner and leaves the container valid.

There are no stored or returned borrows, including `-> &T`, `-> &mut T`,
`Option<&T>` and captured borrows. No separate output parameter, implicit
receiver access, raw `*T` or `*mut T` in safe code. A callable such as
`fn(tile: &mut Pixels, cutoff: U8) -> Int` follows exactly these rules.
Start with module functions as callbacks and pass state explicitly. For
example, a host can store `fn onClick(state: &mut Tool, event: Click)`
alongside an owned `Tool`, then dispatch `onClick(&mut tool, click)`. The
registration owns the tool and pins the code until dispatch has stopped.

## One edit and one undo

Each tile holds at most 256 × 256 straight RGBA8 pixels. The example thresholds
the red channel into black or white and preserves alpha. The host gives the
plugin one tile and a number. The plugin returns a count of white pixels.
The host adapter `plugins#runDither` checks the result and tile dimensions
and translates a plugin failure into `Err(EditError)`.

```sugu
struct Document {
    tiles: Array<Pixels>
    undo: History
}

struct Change {
    index: Int
    before: Pixels
}

// Plugin entry point
fn dither(tile: &mut Pixels, cutoff: U8) -> Int {
    let white = 0
    for p in &mut tile {
        if p.r < cutoff {
            p.r = 0
        } else {
            p.r = 255
            white = white + 1
        }
        p.g = p.r
        p.b = p.r
    }
    return white
}

// Host, with a checked tile index and a preallocated undo ring
fn apply(doc: &mut Document, i: Int, cutoff: U8) -> Result<Int, EditError> {
    let draft = try pixels#duplicate(&doc.tiles[i])
    let white = try plugins#runDither(&mut draft, cutoff)
    let old = replace(&mut doc.tiles[i], move draft)
    history#push(&mut doc.undo, Change(index: i, before: move old))
    return Ok(white)
}

fn undo(doc: &mut Document) {
    if history#empty(&doc.undo) { return }
    let change = history#pop(&mut doc.undo)
    swap(&mut doc.tiles[change.index], &mut change.before)
}
```

These are proposed APIs. `Pixels` supports scoped mutable iteration. Both
fallible calls use `EditError`. After success the host commits without allocation,
callbacks or cancellation points. History drops the oldest entry when full.
Undo drops the displaced edit with `change`. Indices assume stable tile order.
A resize must store layout with history or invalidate those indices.

One full tile costs 262,144 bytes of explicit copying per edit. Passing the
tile, committing and undoing need zero pixel copies. A failed edit drops the
draft and leaves document and history intact. That guarantee comes from this
algorithm. An ordinary call writing through `&mut` can leave partial writes on
error. A multi-tile edit needs all affected drafts ready before commit.

For a worker, move the draft into a job with the document ID, tile index and
revision. Run the same synchronous plugin there. Move the result back, commit
only against the same revision and drop stale results. Require transferable
owners throughout the job. Keep thread-bound handles on their owner thread.
An engine borrowing pixels must finish before the worker releases them. A
retaining engine must take ownership under a separate completion contract.
Physical zero-copy across Rust and WebAssembly still needs compatible storage
and a checked binding [#15](https://github.com/mia-cx/sugu/issues/15).

## Why these limits

| Primary source | What it specifies or demonstrates | Choice for Sugu |
| --- | --- | --- |
| Hylo [parameters][hylo] and [subscripts][subscripts] | Immutable `let` by default, exclusive `inout`, ownership transfer with `sink`, initialization with `set`. Subscripts can yield temporary access. | Keep exclusive access and scoped iteration. Sugu's plain argument is a mutable local snapshot. Return initialized values directly. |
| Swift [ownership][swift-params], [exclusivity][swift-ex], [noncopyable types][swift-copy], [nonescapable types][swift-escape] and [Span][span] | `borrowing`, `consuming` and `inout` distinguish access. A concrete `~Copyable` type can own a unique resource. `~Escapable` restricts escape independently of copying. A returned view needs a lifetime dependency. | Separate duplication from escape. A file can move out, a pixel borrow cannot. Avoid a general type system for views initially. |
| Vale [references][vale] and [generational reference design][vale-gen] | Mutable structs have one owner. Borrow and weak references differ. Weak references need a lock that can fail. The design checks generations at runtime when liveness is uncertain. | Use checked IDs for stale UI selections. Reject invalid safe accesses statically where a borrow is involved. |
| Koka [borrow example][koka-example], [compiler metadata][koka-core] and [Perceus §§2.4–2.7][perceus] | The compiler records parameter borrowing. Precise reference counting can reuse unique storage for functional updates. Persistent use can require copying. Cycles need separate treatment. | Reuse is an optimization. A shared old version cannot guarantee an in-place write. Make the undo copy explicit. |
| Austral [linearity][austral], [references][austral-ref] and [borrow blocks][austral-borrow] | Nested linear values require exactly one consumption. Reference types carry regions. A borrow block restricts use of the original. | Propagate ownership through aggregates. Allow implicit destruction of an unused owner (affine ownership) and infer borrow extent from the call or block. |
| Mojo [argument conventions][mojo] and [return origins][mojo-ref] | `imm`, `mut`, `var`, `ref`, `out` and `deinit` separate roles. `scores^` transfers ownership. A result `-> ref[a, b] String` keeps both origins live. | Mark transfers at use. Decline origin sets and their effect on subsequent calls. |
| Blood [ownership rules 1, 5, 11, 13–16][blood] | Read, `mut` and `move` are declared. Result origins and which parts of a mutable parameter may change can depend on the body. Views can live in records and vectors. | Check bodies against the maximum access declared. Never narrow that maximum for callers based on implementation. |

### Could Blood's rules live in signatures?

Yes. The [spec introduction][blood] explicitly says a body edit can make a
caller fail. Rule 5 lets a live view of `g.name` survive `advance(mut g)` if
only `g.score` changes. Add a write to `g.name` and the caller fails. Rule 11
even distinguishes a slice from owned text behind the same `-> str`. Blood
already documents `-> view str from { a, b }` for naming possible sources.

My inference is that a stable version would declare upper bounds on result
origins and writes, including effects through stored views and indirect calls.
Check the implementation against the bounds and check clients against the
bounds alone. A compiler-generated summary exported from a body still makes
that body part of the public interface if clients rely on its precision.

Sugu can express the common case directly. Declare `advance(score: &mut Int)`
and pass `&mut g.score`. Declaring `advance(g: &mut Game)` always reserves the
whole game. Every owned result has an empty set of borrowed origins.

**Strongest objection.** A library cannot implement `fn row(image: &Image, y: Int) -> &Row`
even when the source is unique and obvious. Repeated pixel access then needs
a scoped loop, a function taking the image and range, or a synchronous visitor.
Keeping two ranges means keeping indices and validating them again. If real
plugins need composable zero-copy views, a single declared source is the first
extension worth testing. It still needs rules for replacement and reallocation.

## What the checker and runtime must agree on

**Calls.** Follow the [bootstrap order](../bootstrap-language.md#evaluation-order)
and [parameter rules](../parameter-passing.md). Bind positional arguments
first, then named arguments, exactly once. Never spread a record over multiple
parameters. Only anonymous record parameters select matching fields. Select
before applying ownership. A projected value copies the selected fields, so
they must be copyable. Borrowed projections access those fields in place.
Named types remain nominal. No overloading, hidden mutable globals or automatic
borrow insertion. Defaults supply fresh or copyable values without accessing
caller locals.

1. Evaluate supplied arguments in written order. Take snapshots and perform
   moves immediately. Evaluate each selected default once in declaration order.
2. Reserve each borrowed place when evaluated, including its indices. Allow
   later reads. Forbid later evaluation that moves, replaces or mutates the
   reserved root. Preparing a second borrow only reserves its place.
3. Activate together at invocation. Overlap requires two readers. A place
   overlaps its ancestors and descendants. Separate record fields are disjoint.
   Treat all indices and slices of one container as overlapping. Reborrowing
   suspends conflicting use of the parent until return. No permission upgrade.
   A `for` or `match` borrow locks its root for the block, including against
   access by the original name. Release reservations on failure.

For indexed assignment evaluate the indices, then the right side, then resolve
the current address and check bounds. The root must still be initialized.
Allow growth on the right. Never cache an element pointer across it.

**Storage for [#22](https://github.com/mia-cx/sugu/issues/22).** Model owned
data as trees. Every independently replaceable heap value has backing its
owner can release or transfer. Build into the destination or transfer existing
backing. A move of a buffer transfers a descriptor and its release obligation,
without copying pixels or retaining a scratch arena. Use inferred regions for
temporaries proven to die together. If a value may escape, choose transferable
storage from the start. Reject an unresolved escape. Never silently rebuild a
tree to promote it. An explicit duplicate can allocate a new tree.

On overwrite, first obtain the replacement, install it, then drop the displaced
owner before the next statement. `replace` transfers that owner to its result
instead. Drop discarded temporaries at the end of their expression and live
locals on leaving their scope. Release dead backing for reuse then, including
inside a running call. The native allocator can pool freed blocks. Count
retained pool capacity separately. JavaScript controls physical reclamation,
but logical invalidation, resource release and loss of host roots happen on
the same schedule. No tracing collector is required by Sugu.

**Cleanup.** Track initialized owners through every branch, including argument
temporaries. Transfer the result before cleanup. Drop independent locals in
reverse declaration order, initialized aggregate parts in reverse construction
order on failure and complete record fields in reverse declaration order.
Resource dependencies must travel inside one opaque owner or be pinned by the
host until the last dependent release. Reject independent moves that would
separate an unprotected dependency. Use bounded, nonthrowing release operations.
Fallible work belongs in an explicit consuming `close(file: File) -> Result<Bool, IoError>`
that discharges ownership on either outcome. Forbid resurrection and registration
into a closing context.

For [failure handling](https://github.com/mia-cx/sugu/issues/23), unwind
initialized owners on a language panic or controlled budget stop, with host
cleanup capacity reserved outside the plugin budget. Return a failure at the
embedding boundary. The CLI reports a panic and exits 101. Process abort or
host exhaustion carries no cleanup guarantee. Keep foreign frames outside
Sugu unwinding. Use host-owned jobs and cancellation points until suspended
Sugu functions have their own checked ownership rules.

**Interfaces for [#26](https://github.com/mia-cx/sugu/issues/26).** Export
canonical module and type identities, parameter names, order, modes, types,
default availability and versioned default evaluators, owned result type,
generic bounds and conditional copyability, transfer between threads, cleanup
and ABI requirements. Include required [capabilities](https://github.com/mia-cx/sugu/issues/21)
and the callback contract (initially no captured environment). The same
contract must survive trait dispatch, callable fields and generic instantiation.
Never infer a weaker public mode from a body. A read-only body behind `&mut`
earns the [planned lint](../parameter-passing.md#unnecessary-mutable-borrow-lint).
The caller still grants exclusive access.

## Audit verdicts

These are expected outcomes for the [ranked blockers](../compiler-audit.md#ranked-blockers)
and the [concrete plan review](../compiler-audit.md#review-of-the-concrete-bootstrap-plan).
“Rejected” includes unsupported features. Snippets use illustrative functions,
including invalid programs and deliberately broken lowering.

### 1. Independent values

| Case | Example | Verdict |
| --- | --- | --- |
| Nested resource | `let b = a` where `a.files: Array<File>` | Rejected. `let b = move a` transfers one cleanup duty per file. A later `use(&a)` fails. Duplicating an OS handle needs a fallible API. |
| Nested mutable alias | `let b = a` then `paint(&mut b[0].rows[0])` on plain data | Accepted. The original inner row stays unchanged. Copying just the outer array fails this test. |
| Borrow before copy | `for p in &mut a { let b = a }` | Rejected. No outstanding writable alias can bypass a later copy barrier. |
| Hidden authority | `Box(run: fn() { paint(&mut doc) })` or `let b = foreignHandle` | Rejected. Register a module function and pass `&mut doc` on invocation. External identity and host effects are outside the independent data guarantee. |

### 2. Escape, movement and retention

| Case | Example | Verdict |
| --- | --- | --- |
| Local or nested borrow | `let r = &text`, `return &text`, `return Project(token: Token(text: &text))` | Rejected separately. Return owned text or keep offsets with owned source text. |
| Conditional origin or closure | `if first { return &a } else { return &b }` or `return fn() { read(&a) }` | Rejected even for caller-owned inputs. Return a selected index or an owned snapshot. |
| Cycles, self-reference and repeated edges | `n.next = &n`, `x.ptr = &x.data`, `Pair(a: move p, b: move p)` | Rejected. Two uses of a copyable `p` produce independent values. Store graph nodes once in a table and repeat validated IDs. |
| Shared backing at reset | `let b = a` then `reset(scratch)` while `b` survives | Defined as an independent copy. Reject lowering that retains pointers into reset space. A future copy-on-write optimization must keep all backing alive, detach nested paths before mutable access and balance releases on reset. |
| Reallocation or replacement | `for p in &mut xs { Array#push(&mut xs, 1) }` or `for p in &xs { xs = fresh() }` | Rejected even with a live arena. A reserved or active borrow also prevents `move xs`. |
| Overlap | `f(&mut a, &a)`, `f(&mut xs[i], &mut xs[j])`, `f(&mut xs[0..4], &xs[2..6])` | Rejected. Use a checked primitive such as `Array#swap(&mut xs, i, j)` or process ranges sequentially. |
| Repeated overwrite | `while running { state = step(&state) }` or `map[k] = fresh()` | Defined. Drop each displaced tree during that iteration. Moving a helper call into the loop alone cannot fix arena retention. |
| Retained leaf and siblings | `doc.label = parsed.title` then `preview.label = parsed.title` | Accepted for copyable text. Retain two independent values, no parser arena. Two destinations cannot take the same unique buffer. Borrow sequentially or explicitly duplicate. |
| Skewed recursive return | `return Expr::Negate(inner: move tree)` | Accepted. Transfer the subtree without a recursive copy at each parent. A fallback that repeatedly copies on return violates the move contract. |

### 3. Cleanup, callbacks and cancellation

| Case | Example | Verdict |
| --- | --- | --- |
| Dependency after transfer | `let next = move gpuBatch` | Accepted for a bundle owning the device and buffers. Release buffers before the device regardless of move order. Reject a loose buffer with an unpinned device dependency. |
| Partial construction and failed argument | `Pair(a: openA(), b: try openB())` or `send(move f, try check())` | Defined. On failure release A or the transferred argument once. No incomplete pair cleanup, call to `send` or restoration of `f`. |
| Replacement, early exit and panic | `f = openA()`, `return move f`, `try fail()`, `panic("bad")` | Defined individually. Close displaced owner, transfer returned owner, unwind live owners on error or panic. A failed explicit close reports failure once. Reject fallible finalizers. |
| Scope boundaries | `break` or `try fail()` after `let f = openA()` inside a loop | Defined. Break drops loop locals only. Propagation exits the function, retaining caller state and the returned error. |
| Escaping or suspended borrow | `spawn(&tile)`, `await work(&tile)`, `let copy = taskWithFile` | Rejected. Move owned input into a host job. No captured closures or suspension in the initial language. |
| Cancel during use | `cancel(job)` before start, between steps or during foreign completion | Defined. Drop queued input once, unwind a stopped job at a safe point, or defer release until the in-flight user acknowledges completion. Refuse teardown while busy. |
| Retained callback on unload | `unload(plugin)` while a Lua callback is registered or executing | Follow the [unload order](../interop.md#plugin-model). Stop entry, unregister and drain. Refuse if still reachable. Run dependent cleanup with Lua roots and code live, then unroot and release storage and context. |

### 4. Calls and separate compilation

| Case | Example | Verdict |
| --- | --- | --- |
| Whole record versus one parameter | `read(cfg)` for `read(config: Config)` versus `read(path: Path, encoding: Encoding)` | Accepted only for the first. No spreading, recursive wrapping or overload selection. Reject duplicate declarations, missing or double-bound arguments and `f(a: 1, 2)`. |
| Mixed arguments and defaults | `f(log("a"), c: log("c"))` with logging defaults for `b` and `d` | Defined trace `a c b d`, each once. Reversed named arguments log in written order. |
| Snapshot versus alias | `f(x, &mut x)` or `f(target: &mut x, saved: x)` | Accepted for copyable `x`. Starting at 1, writing 2 to target then printing saved yields 1, including nested fields. |
| Later mutation | `f(x, mutateAndReturn(&mut x))` versus `f(mutateAndReturn(&mut x), x)` | Accepted. The snapshot sees the old value in the first call and the new one in the second. |
| Reserved read, mutation or move | `Array#push(&mut xs, xs[0])`, `f(&mut xs[0], grow(&mut xs))`, `f(&xs, move xs)` | First accepted for a copyable element. Others rejected. `f(move xs, &xs)` fails because the owner is gone. |
| Growth before store | `xs[i] = growAndReturn(&mut xs)` | Accepted. Store into new backing or panic on new bounds. Reject a lowering that uses a cached old address. |
| Extra finalizable field | `read(cfg)` for `read(c: { path: Path })` with `cfg.file: File` | Accepted for copyable `Path`. Copy only the path. The file stays open with its owner. Reject moving the full record to project one field. |
| Projected reborrow | `edit(&mut cfg, &mut cfg)` selecting `{x}` and `{y}`, or twice `{x}` | First accepted like `edit(&mut cfg.x, &mut cfg.y)`. Second rejected. Inside, `forward(&mut c.x)` reborrows the original field exclusively. Reject upgrading a read projection. |
| Missing origin | `fn pick(a: &T) -> &T` or `pick(&make())` | Rejected. Bind a local and borrow it for a call returning owned data. Reject a trait implementation or callable field that changes the declared mode. |
| Library replacement | `edit(x: &T)` becomes `edit(x: &mut T)` | Reject stale linkage. Recheck clients on contract changes, including names, defaults, copyability or ABI. A private body edit preserving the contract cannot change ownership acceptance. |
| Identity and initialization | `net.sg` plus `net/module.sg`, cyclic runtime initializers, or two aliases named `net` | Rejected. Use [module paths](../modules.md) within a pinned package identity. Literal constants require no initialization order. Imports alone can cycle. |
| Forged bytecode | `load(moduleWithDoubleDrop)` | Rejected. Accept checked source initially. Block untrusted serialized code until types, ownership transitions, cleanup edges and capabilities can be validated. |

### 5. Backend and foreign boundaries

| Case | Example | Verdict |
| --- | --- | --- |
| Number rounding | `4294967295 * 4294967295` as wrapping U32 | Rejected in the [bootstrap subset](../bootstrap-language.md#arithmetic). If wrapping is added, require 1 via [modular multiplication][imul]. Checked `46341 * 46341` panics. |
| Numeric boundaries | `9007199254740993` as I64, `MIN / -1`, `MIN % -1`, `7 / 0` | Exact integer via BigInt on JS, overflow panic, zero, division panic respectively. Follow [alpha arithmetic](../alpha.md) and preserve traps through folding. Reject unsupported shifts, floats and implicit conversions. |
| Bad C lowering | `int32_t r = a + b` before overflow check, or `restrict` on overlapping snapshots | Reject both lowerings. Use [checked builtins][gcc] and explicit sequencing. Check division before executing it. No initial `restrict`. Compare fields, never padding. Check ABI layout against a target C fixture. |
| Host retains stale object | `read(oldAddress)` after overwrite, grow, move, drop or region reset | Invalid. A checked interpreter must trap even if the host object survives. Track logical owner, storage generation and initialization separately from reachability. |
| Retention and reentry | `foreign#keep(&draft)` or a callback reentering `paint(&mut draft)` mid-call | Reject retention of a borrow and block conflicting reentry at the adapter. Require owned transfer or explicit copy for retention. A lying native binding is outside the safe guarantee. |
| Dynamic conversion | `decode(jsRecord)` or `decode(luaTable)` with a getter, metatable or wrong type | Reject executable accessors at the data boundary. Accept only trusted inert data or staged validated copies before borrowing. On failure release initialized parts and translate errors locally. Never unwind through an incompatible ABI. |
| Incorrect shared lowering | `print(1)` then `print(2)` | Required output 1 then 2. Reject a reversed trace even when all backends agree. Compare against hand-written expectations. |
| Unsupported host capability | `dom#draw(&image)` under a host without DOM | Reject at capability binding. Mark that target case unsupported, separately from pending or failed portable tests. |

### Evidence still needed

Use the [bootstrap proof cases](../bootstrap-language.md#proof-cases) plus
the examples above as independent expectations. Compare metadata-only calls
with whole-program checking. Inject stale-address and double-drop operations
into checked execution. Compare cleanup and output traces on every supported
backend within its resource limits. Record which frontend and backend ran.
Neither shared IR agreement nor a self-hosting fixed point proves correctness.

Run the [feasibility gates](../compiler-plan.md#feasibility-gates) with all
owned storage included. Measure native peak bytes, retained bytes, copied
bytes and release counts. For a fixed live set and capped undo history,
20,000 overwrites may retain at most one extra live document versus 10,000.
Repeat with one retained leaf from a large temporary tree. For a skewed tree
and growing map at N, 2N and 4N, require at most 3× peak and copied bytes per
doubling. These are acceptance criteria. The experiment belongs to #22.

**Decision for Mia.** Approve move-only data even without a finalizer, explicit
transfer from named owners, and call-scoped borrowing with owned results only.
This keeps [independent values](../../DIRECTION.md#design-constraints) for
ordinary data. The cost is explicit buffer duplication for snapshots, individual
release work on replacement and fewer ways to write zero-copy accessors.

[hylo]: https://github.com/hylo-lang/hylo-lang.github.io/blob/f0ed03be3748a7feb03a3223373e5cea338cf51c/src/content/docs/docs/user/language-tour/functions-and-methods.mdx#L105-L363
[subscripts]: https://github.com/hylo-lang/hylo-lang.github.io/blob/f0ed03be3748a7feb03a3223373e5cea338cf51c/src/content/docs/docs/user/language-tour/subscripts.mdx
[swift-params]: https://github.com/swiftlang/swift-evolution/blob/d0aae69cad105358714847c79c2d4be5f16019fb/proposals/0377-parameter-ownership-modifiers.md
[swift-ex]: https://github.com/swiftlang/swift-evolution/blob/d0aae69cad105358714847c79c2d4be5f16019fb/proposals/0176-enforce-exclusive-access-to-memory.md
[swift-copy]: https://github.com/swiftlang/swift-evolution/blob/d0aae69cad105358714847c79c2d4be5f16019fb/proposals/0390-noncopyable-structs-and-enums.md
[swift-escape]: https://github.com/swiftlang/swift-evolution/blob/d0aae69cad105358714847c79c2d4be5f16019fb/proposals/0446-non-escapable.md
[span]: https://github.com/swiftlang/swift-evolution/blob/d0aae69cad105358714847c79c2d4be5f16019fb/proposals/0447-span-access-shared-contiguous-storage.md
[vale]: https://vale.dev/guide/references
[vale-gen]: https://vale.dev/blog/generational-references
[koka-example]: https://github.com/koka-lang/koka/blob/facb7932ce6871fdb063f762a304bd8238f35fba/test/bench/koka/lookup-borrow.kk
[koka-core]: https://github.com/koka-lang/koka/blob/facb7932ce6871fdb063f762a304bd8238f35fba/src/Core/Borrowed.hs#L82-L117
[perceus]: https://www.microsoft.com/en-us/research/wp-content/uploads/2020/11/perceus-tr-v1.pdf
[austral]: https://austral-lang.org/spec/spec.html#linearity
[austral-ref]: https://austral-lang.org/spec/spec.html#read-ref
[austral-borrow]: https://austral-lang.org/spec/spec.html#stmt-borrow
[mojo]: https://github.com/modular/modular/blob/15ef3b795b69956f49c92370d7a7e15b89e12416/Mojo/docs/site/manual/values/index.mdx#L218-L446
[mojo-ref]: https://github.com/modular/modular/blob/15ef3b795b69956f49c92370d7a7e15b89e12416/Mojo/docs/site/manual/values/lifetimes.mdx#L394-L517
[blood]: https://github.com/anomalyco/blood/blob/bba8ae6bbabb72d694ec06b3ec5f2e93d14cc772/docs/features/ownership-spec.md
[imul]: https://tc39.es/ecma262/multipage/numbers-and-dates.html#sec-math.imul
[gcc]: https://gcc.gnu.org/onlinedocs/gcc/Integer-Overflow-Builtins.html
