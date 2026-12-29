# What survives a failed plugin call?

Proposal for [#23](https://github.com/mia-cx/sugu/issues/23) · 2026-12-29

**Keep the last committed document, its undo history and the last good
picture.** Give the plugin a private draft. Publish it once, after the whole
command succeeds. A panic, cancellation or exhausted budget stops the command
and returns a reason to the host. A file write or network request may already
have reached the outside world.

## The concurrency rule for the language prompt

> A host scope owns each job. Call `jobs#start(run: work, with: move data,
> then: finish)` with named functions and transferable, owned input. No
> captures, borrowed inputs or suspended calls. Jobs share the command's
> limits. Cancel stops new work and ends running code at the next check.
> Only a live owner can receive a result. The host waits for jobs to stop
> before freeing their scope.

### One background edit

Proposed host API. The editor binds `Jobs` to the current document and tool.
The returned ID lets that owner call `jobs#cancel(id)`. Losing the ID leaves
the host responsible for the job.

```sugu
fn start(input: Pixels) -> Result<JobId, StartError> needs {Jobs, Resize, DocumentEdit} {
    return jobs#start(name: "Half size", run: shrink, with: move input, then: install)
}

fn shrink(input: Pixels) -> Result<Pixels, ResizeError> needs {Resize} {
    return engine#half(&input)
}

fn install(image: Pixels) -> Result<Bool, EditError> needs {DocumentEdit} {
    return document#replaceImage(move image)
}
```

`start` returns when the host accepts the work. The command remains pending.
Wait for the submitting call to succeed before dispatch. If it fails or the
job is cancelled in the queue, drop the input once. Otherwise move it to
the worker. The [permission checker](permissions.md#what-flows-through-a-dependency)
includes both functions in the caller's requirements. The host binds each
function separately to its current, permitted subset. Here only `install`
can edit. A worker inherits no borrowed providers, live document or UI handles.

On success the host calls `install` once inside **Half size**. On failure it
reports the reason to the owner if still present. No completion code runs
for a rejected result. Start with one worker per command. The pipeline can
schedule independent commands. Defer guest-created task trees, shared
mutable data and `await`.

## What callers can rely on

| Exit | Who gets control | What happens to live owners |
| --- | --- | --- |
| Ordinary `Err(e)` | Sugu caller can match it or return it with `try`. | Transfer the error and release the callee's other owners. |
| Panic, including an arithmetic trap | Stop all enclosing Sugu calls up to the host entry. Report `Panic` with message and source location where available. No guest catch. | Unwind initialized owners. The CLI then reports the panic and exits 101. |
| Cancel or budget refusal | Same boundary, distinct `Cancelled` or `Budget(resource)`. Guest code cannot ignore it or turn it into success. | Same cleanup, even at zero fuel. |
| Worker lost or killed | Host reports worker loss unless it already recorded a cause, such as a timeout. | Assume guest cleanup never ran. Release host holdings after confirming their last use. |
| App process abort, machine crash or actual host exhaustion | No return guaranteed. | No cleanup or durability guarantee. Saving and crash recovery are separate. |

This would replace the [bootstrap rule](../bootstrap-language.md#errors-and-panics)
that a panic exits without cleanup. Today's [embedding API](../embedding.md#errors)
already returns a Sugu panic as data. A Rust host callback panic can still
escape it. Wrap trusted foreign calls on their own side of the ABI. A native
abort in the editor process can still take the editor down.

**Unwinding leaves writes in place.** An `&mut` slot stays initialized, but
a function may update a layer and fail before reconnecting its blend. A
caller handling `Err` sees that prefix. An embedding host reusing the same
state after a panic would see it too. Hand out mutable access only to state
you can discard or repair. Drop failed invocation state and build the next
call from the last accepted data with a fresh stack.

### How the core protects the document

1. The core opens [one named edit](plugin-platform.md#undo-across-plugins).
   Nested plugins write into the same draft. A failed nested edit invalidates
   the whole command even if its caller handles the error. A handled lookup
   error outside the edit service need not invalidate it.
2. Keep unchanged records and image data immutable. Stage replacements only.
   Validate the returned draft, finish fallible closes and reserve history
   space before publishing. Committed data and its storage charges must
   belong to the core so undo works after unload.
3. Serialize publication with cancellation and edits. Recheck the live job,
   owner, plugin generation, grants, budget and original document revision.
   Install the new document and its one undo entry together, with no callbacks,
   allocations or cancellation checks in between. Advance the revision even
   on undo. A stop before this point wins. After it, the edit stands.

Rendering has its own publication check. A failed render keeps the committed
edit, marks the old preview stale and blocks export until a good render.
A failed command creates no undo entry. Never replay a command automatically
after worker loss. External effects can survive even when the reply is lost.

## How work stops

**While running.** The host marks the job cancelled and closes admission to
services and callbacks immediately. Check before dispatch, on function entry
and loop back edges, between chunks of bulk work, around host calls and
before publication. The runtime returns a private stop status through
generated cleanup paths. Sugu code needs no token parameter or polling
loop. Never interrupt a move between transferring an owner and recording
who must release it.

**Inside the [Rust engine](native-interop.md#cancellation).** Signal its poll
flag. Leave the input, output, engine, callback context and code pinned until
the blocking call returns. Discard partial output. Reuse the engine after
ordinary failure or cancellation. Recreate it after panic. On web, losing a
worker can lose the entire Wasm memory, so keep the source outside it. A
prior trilinear resize took 294 ms to stop. Fuel cannot interrupt foreign
code. Use a host deadline and terminate an isolated worker where possible.
For an unresponsive in-process call refuse unload and retain its resources.

**On close or [reload](https://github.com/mia-cx/sugu/issues/24).** Retire the
owner or plugin generation before accepting another result. Unregister
callbacks, cancel queued and running work, join workers and drain callbacks
already inside the host. A late message can acknowledge completion and
release its payload. It cannot enter old or replacement code. Use host-issued
job identities that never alias a later job. Keep dependencies live through
[cleanup and unload](../interop.md#plugin-model). A replacement gets new
bindings and no pending calls. Saved data migration belongs to #24.

### Who pays

- **One command budget.** Debit one host counter across submission, nested
  services, worker, completion and retries. Charge bulk work by size. A
  nested plugin also obeys its own limits. Reserve before dispatch so two
  workers cannot each spend the same remainder. Only the host can authorize
  a fresh command. An independent deadline covers blocked calls.
- **Memory stays charged while held.** Enforce [plugin and host totals](replaced-state.md#plugin-limits-and-webassembly)
  across jobs, drafts, stack, messages, logs and retained buffers. Reserve
  before acquisition and refund only returned capacity. Cancellation alone
  releases no quota. A new call gets fresh fuel under the same live limits.
- **Prepay release.** Reserve bounded cleanup work and storage per acquisition
  outside guest fuel. [Drop live locals](ownership-signatures.md#what-the-checker-and-runtime-must-agree-on)
  in reverse declaration order and partial values in reverse construction
  order. Skip moved values.
  Allow only bounded, nonthrowing releases. No new jobs, guest callbacks
  or general I/O during cleanup. A fallible flush belongs in an explicit
  consuming close. A release reporting a second fault consumes its handle
  once, records a secondary diagnostic and leaves the first cause intact.
  Continue independent releases. Quarantine anything still in use.

## What the model did

[The Rust model](failure/model.rs) starts with a previous undo entry. A
worker thread edits two records and two pixels. Each row gives the expected
partial state **before** running the case. The host exchanges messages with
the worker at each stop and charges one unit per check. The file service
appends one byte on open. The engine polls between pixels.

All **32** combinations below matched. Each row ran once for each cause
of failure (panic, ordinary error, cancellation and exhausted fuel). The
live document stayed at `00 / 00` and its history did not change.

| Stop | Draft records / pixels | Bytes kept / closes | Cases passed |
| --- | --- | --- | --- |
| Queued, before starting | 00 / 00 | 0 / 0 | 4 |
| File open | 00 / 00 | 1 / 1 | 4 |
| First record written | 10 / 00 | 1 / 1 | 4 |
| Nested call wrote second record | 12 / 00 | 1 / 1 | 4 |
| Engine running, file open | 12 / 30 | 1 / 1 | 4 |
| Image complete | 12 / 34 | 1 / 1 | 4 |
| File closed | 12 / 34 | 1 / 1 | 4 |
| Just before publication | 12 / 34 | 1 / 1 | 4 |

| Other cases | Expected and observed |
| --- | --- |
| Document changed before publish | Stale. Keep the competing edit and its history entry. |
| Plugin unloaded and replaced, or owner replaced | Cancelled in both cases. Discard even a complete result. |
| Undo storage refused | Budget. No change to document or history. |
| Explicit close failed | Ordinary error. One close attempt. |
| Engine panic then release failed | Panic plus one secondary diagnostic. Retire engine and consume file once. |
| Worker connection severed inside engine | Worker lost. Join, retire engine and close file once. |
| Callback immediately after cancel, then old ticket during next call | Rejected. Neither writes another byte. |

After **all 39 stops**, the same host accepted a fresh edit, produced
`12 / 34` and added one named undo entry. Undo restored the exact prior
data and history. The model uses statuses for guest traps and a disconnected
channel for worker loss. It checks cleanup counts and engine retirement.
Real process death, native interruption, allocator limits, hostile messages
and arbitrary thread schedules remain untested. The isolated desktop helper remains
[a proposal](https://github.com/mia-cx/sugu/blob/94dcc5758313f14839107a25b939a560df815cde/docs/research/plugin-format.md#limits-on-every-target).

I also ran `cargo run --example embed`. After a host error, arithmetic panic
and fuel exhaustion the next checkout succeeded. The balance went from 40
to 30. This checks today's scalar call boundary only.

## What unwinding costs

[Eight Rust frames](failure/cost.rs) each hold one owner. Both exits verify
reverse release order. The first two builds propagate a status. The third
raises and catches a real Rust panic with printing disabled.

| Rust build | Stripped bytes | Code bytes (`.text`) | Success ns | Stop ns |
| --- | ---: | ---: | ---: | ---: |
| Status, abort on Rust panic | 316,792 | 242,132 | 12.4–13.4 | 12.5 |
| Status, Rust unwinding enabled | 318,944 | 243,444 | 11.7–14.0 | 11.4–12.2 |
| Catch Rust panic | 320,128 | 244,180 | 11.2–11.5 | 4,306–4,993 |

Catching added **3,336 bytes** over the first binary. The slow path includes
panic construction and catching. All builds include Rust's standard library
and some unwind metadata. Resident memory and per-function costs in Sugu
remain unknown. Use explicit stop propagation first.
The interpreter can walk its existing heap stack. Native code can share
cleanup branches with ordinary returns.

Run `taskset -c 23 sh docs/research/failure/run.sh` from the root on Linux
with Rust and GNU `size`. Omit `taskset -c 23` if that CPU is unavailable.
About seven seconds per run. Linux amd64, Ryzen 9 7950X VM, Rust 1.97.0,
size optimization and fat LTO. Ranges span three runs of nine batches each,
taking the median per run. Each batch did 100,000 successes or 10,000 stops.

## What to borrow

| Primary source | Choice for Sugu |
| --- | --- |
| [Swift task groups](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0304-structured-concurrency.md#task-groups) join children on scope exit. Cancellation is cooperative. | Put the scope in the host so a button handler can return immediately. |
| [Rust panics](https://doc.rust-lang.org/reference/panic.html#unwinding) can unwind or abort. [Mutable references](https://doc.rust-lang.org/std/panic/trait.UnwindSafe.html) can expose broken invariants after recovery. | Unwind owners and protect document invariants separately. |
| [Erlang supervisors](https://www.erlang.org/doc/system/sup_princ.html) monitor children and decide which to restart. | Replace a failed worker. Leave replay to the user. |
| [Kotlin coroutines](https://kotlinlang.org/docs/coroutines-cancellation.html) check cooperatively. Catching a cancellation exception can break propagation. | Generate checks and keep cancellation outside guest error handling. |
| [Zig](https://ziglang.org/documentation/0.15.2/#errdefer) runs deferred actions in reverse and can restrict them to error returns. | Generate cleanup from ownership. Avoid author-written failure paths for release. |
| [Go contexts](https://pkg.go.dev/context#CancelFunc) propagate cancellation. Calling cancel does not wait for work to stop. | Separate revocation from the final join. |
| Blood offers [scoped forks and a Tasks service](https://github.com/anomalyco/blood/blob/87bb2d62f564a5ee3f1651244f6c8250bfc4014a/docs/guide/concurrency.md). [Traps skip defers](https://github.com/anomalyco/blood/blob/87bb2d62f564a5ee3f1651244f6c8250bfc4014a/docs/guide/effects.md). | Keep the service and join rule. Controlled stops must still release resources. |

**Strongest objection.** Returning a status through every fallible call can
cost more code and normal-path branches than native exception tables in a
large program. Eight frames cannot settle that. Compare emitted code on a
real editor pass before fixing a native ABI. Keep the observable cleanup
contract the same whichever implementation wins.

**Decision for Mia.** Adopt host-owned jobs with named functions for v1 and
require cleanup on controlled stops, with atomicity confined to the core's
named edit? I recommend both.
