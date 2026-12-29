# What frees state that has been replaced?

**Recommendation for [#22](https://github.com/mia-cx/sugu/issues/22)** — give every
independently replaceable value its own backing. Use the system allocator for
these owners. Use a reusable region when the compiler can prove a whole batch
dies together. The displaced owner releases its backing during the edit.

In the image editor, doubling the edits from 10,000 to 20,000 retained **zero
extra buffer bytes** with this mix. The [old regional plan](../memory-management.md)
kept another 2.66 GB. The mixed runtime took 5.13 µs per edit against Rust's
5.17 µs. Its main advantage over individual allocation showed up in a frame
that built, visited and discarded 1,000 elements together.

This is [hand-written C](replaced-state/bench.c) following the
[ownership rules](ownership-signatures.md#what-the-checker-and-runtime-must-agree-on).
The compiler still emits scalar programs.

## What to emit

1. **Choose backing before construction.** Keep fixed local data inline or
   on the stack. For dynamic data, follow owned edges, including through
   aggregates and branches. A return, transfer to an unknown callee, store
   through `&mut`, callback, job or independently replaceable slot can give
   backing a new lifetime. Build it directly as an owner. A known destination
   can supply the allocation context. If only the optimization is uncertain,
   use owned storage. Reject a borrow escape or an unproven transfer out of
   existing scratch storage. Never promote by silently copying a graph.
2. **Replace in order.** Finish the right side, install it, then drop the
   displaced owner before the next statement. `replace` instead gives it
   to the caller. A full undo ring drops the evicted entry. A failed draft
   drops only the initialized parts. Carry cleanup obligations through moves
   and unwind them on every controlled exit. Use iterative release for deep
   chains.
3. **Reset scratch at the last use of the batch.** A frame's temporary tree
   qualifies when every path ends its use before reset. A loop replacing
   values within one call needs a shorter reset point or individual drops.
   Only plain data skips destruction. Run any required cleanup before reset.
   Keep one bounded scratch page and return overflow pages.
4. **Move large values by descriptor.** Keep a pointer, extent and release
   obligation for a pixel buffer. Duplicating one 256 × 256 RGBA8 tile copies
   262,144 bytes. Moving it through commit and history copies no pixels. Start
   with short UTF-8 strings inline if they fit in the existing owned string
   descriptor with a length tag. Store longer strings in owned buffers.
   The 8-byte leaf below supports independent small copies. It establishes
   no optimal string threshold.
5. **Use one system heap for ordinary native owners.** Give each executing
   thread its own scratch cursor with nested marks. Let the system handle
   cross-thread frees of transferable owners. Avoid another per-thread
   size-class cache until a concurrent workload justifies its retained pages.

### Plugin limits and WebAssembly

Give each plugin instance a separate, host-controlled allocation context
shared by its workers. Reserve budget atomically **before** acquiring a page,
large block or host resource. Charge actual rounded capacity, including
metadata, unused pool slots, scratch, stacks, code and retained host buffers.
For a hard limit use host-sized pages and dedicated large mappings with known
costs. A request-size counter around arbitrary `malloc` misses allocator
overhead. Reuse slots without charging twice. Refund only when the instance
returns capacity. Refuse an over-budget acquisition before publishing state.
Keep emergency cleanup space outside the plugin's control.

On unload stop admission, cancel and join jobs, drain callbacks, then run
cleanup while dependencies and code are still present. Revoke handles and
release every tracked page and mapping, including caches. Any surviving host
result must already have independent backing or an explicit transfer of both
ownership and accounting. A pointer into the plugin would prevent unloading.

For WebAssembly, keep the same drops and scratch resets. Use offsets and free
lists in private linear memory, set a maximum and check page growth against
the remaining budget, including host charges. Reuse freed space inside the
instance. Linear memory keeps its high-water size until the host releases the
instance, memory and all views. Crossing distinct memories can require an
explicit copy. Neither the plugin allocator nor WebAssembly ran here.

## Replacement gate

The [gate](../compiler-plan.md#feasibility-gates) compares backing still held
by the runtime before teardown. It includes dead arena bytes and reusable
pages. Counting only reachable payload would let every policy pass.
The limit uses one current document, excluding undo and the label log.

| Extra bytes at 20,000 vs 10,000 | Limit | Regions | System | Classes | Mixed |
| --- | ---: | ---: | ---: | ---: | ---: |
| Image | 4,194,304 | 2,662,240,000 | 0 | 0 | 0 |
| Fixed map | 98,304 | 917,616 | 0 | 0 | 0 |
| Retained leaves | 131,584 | 1,353,239,680 | 83,816 | 83,816 | 83,816 |

**Regions failed all three. Every other policy passed.** The extra labels
themselves cost 80,000 bytes. Rounding accounts for the remaining 3,816.
The label log grows intentionally. No discarded sibling has to stay alive.

| At 20,000 edits | Final live bytes | Peak live bytes | Bytes copied | Logical drops |
| --- | ---: | ---: | ---: | ---: |
| Image | 6,291,456 | 6,553,600 | 5,242,880,000 | 19,992 |
| Fixed map | 98,304 | 98,400 | 0 | 20,000 |
| Retained leaves | 291,584 | 423,168 | 2,621,600,000 | 1,300,000 |

- Image edits cycle over 16 tiles. Clone one tile, change one channel of
  one pixel and move the original into an eight-entry undo ring.
- The dense map replaces one of 1,024 owned 96-byte records per step.
- Each edit rebuilds 64 separately allocated 2 KiB lines and their pointer
  table. Copy the first eight bytes of one old line into a pre-sized log,
  then drop the whole old document. No borrowed view survives.

## Growth gate

**All four policies passed** both doublings. Peak live and allocator backing
grew at most 2× and copies at most 2.001×, below 3×. The table shows mixed
storage in bytes, including both tables during growth.

| Work | Nodes | Peak live | Peak backing | Copied |
| --- | ---: | ---: | ---: | ---: |
| Symbols | 32,768 | 2,359,296 | 2,367,456 | 786,240 |
| | 65,536 | 4,718,592 | 4,726,752 | 1,572,672 |
| | 131,072 | 9,437,184 | 9,445,344 | 3,145,536 |
| Skewed tree | 32,768 | 786,432 | 786,432 | 0 |
| | 65,536 | 1,572,864 | 1,572,864 | 0 |
| | 131,072 | 3,145,728 | 3,145,728 | 0 |

All languages use the same open-addressed symbol table, doubling at half
capacity and reinserting 24-byte entries. Sequential IDs with an odd
multiplier avoid collisions here. Each unary expression wraps the previous
owner without traversing it. Construction and teardown are iterative.
These stand-ins isolate growth and transfer. The parser, checker, emitter
and resource-finalizer gates remain open.

## Speed and resident memory

Median of six run means in **ns per operation**. Each operation is one edit,
insertion, new expression parent or whole frame. Sizes are 20,000 edits,
131,072 nodes and 2,000 frames. A frame builds a binary tree of 1,000
individually addressed nodes, reads it and drops it before the next frame.

| Work | Regions | System | Classes | Mixed | Rust | Go |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Image | 121,573 | 5,049 | 5,284 | 5,130 | 5,166 | 8,392 |
| Map | 61.6 | 25.0 | 22.6 | 24.6 | 27.3 | 111.7 |
| Leaves | 59,756 | 3,665 | 3,641 | 3,618 | 3,439 | 9,019 |
| Symbols | 56.9 | 95.2 | 58.2 | 98.8 | 91.5 | 103.2 |
| Tree | 37.8 | 40.4 | 35.0 | 39.5 | 39.9 | 54.6 |
| Frame | 4,394 | 11,904 | 5,176 | 3,825 | 15,586 | 23,755 |

Median **peak / final RSS in MiB**. A single number means both round to
the same value. RSS includes the process, runtime and timing array.

| Work | Regions | System | Classes | Mixed | Rust | Go |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Image | 5,084 | 8.09 | 8.08 | 8.10 | 8.56 | 17.33 |
| Map | 3.76 | 1.93 | 1.94 | 1.96 | 2.40 | 6.00 |
| Leaves | 2,583 | 2.26 | 2.27 | 2.25 | 2.63 | 7.93 / 7.72 |
| Symbols | 14.71 | 10.93 / 8.83 | 10.91 / 8.83 | 10.93 / 8.83 | 11.55 / 9.23 | 16.21 |
| Tree | 6.65 | 6.66 | 6.67 | 6.66 | 7.09 | 8.04 |
| Frame | 1.74 | 1.74 | 1.76 | 1.70 | 2.19 | 8.43 |

Spread of run means and median tail statistics in ns. The slowest 1%
column averages those operations within each run. Rare resizes can raise
the mean above p99.

| Work | Mixed range | Mixed p99 | Mixed slowest 1% | Rust range | Rust p99 | Rust slowest 1% |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Image | 4,881–5,659 | 10,065 | 38,647 | 4,887–5,556 | 8,916 | 35,454 |
| Map | 24–26 | 31 | 41 | 26–33 | 40 | 70 |
| Leaves | 3,541–3,918 | 5,885 | 10,132 | 3,316–3,791 | 5,690 | 10,868 |
| Symbols | 62–107 | 241 | 6,262 | 81–128 | 216 | 5,860 |
| Tree | 38–42 | 40 | 1,276 | 39–42 | 40 | 1,243 |
| Frame | 3,669–4,056 | 5,546 | 9,443 | 15,049–17,839 | 25,320 | 33,068 |

### What the allocator keeps

The [C runtime](replaced-state/store.h) uses 64 KiB pages for regions and
16-byte size classes through 256 bytes. Regions put persistent results in
one caller arena until exit. System frees each allocation individually.
Classes return slots to per-size free lists and send larger requests
directly to glibc. Mixed uses glibc for every owner. Only frame nodes
qualify for scratch here. All modes release all backing at teardown.

- For the fixed map, glibc gives 106,496 usable bytes for 98,304 live,
  including 8,192 bytes of internal fragmentation. Classes fit each slot
  exactly but keep 131,088 bytes in two pages, leaving 32,784 bytes for
  headers, rounding and unused slots.
- With 131,072 tree nodes, classes waste 1,048,576 bytes rounding 24 to
  32 bytes. System allocations report zero usable slack here. Their own
  headers still cost space. Both processes peak near 6.7 MiB.
- After each frame the mixed runtime keeps 65,544 usable bytes for zero
  live nodes. System-only keeps zero application allocations. Both report
  135,168 bytes of glibc heap including the harness.

The symbol speed gap cannot be credited to pooling. Even the smallest
table is 384 bytes. GCC emitted `calloc` in the system and mixed builds
and `malloc` plus `memset` in the class build. These touch pages differently.

**Strongest objection.** Individual allocation alone passes every gate.
Only the frame uses scratch, and a flat reusable element array might remove
its advantage without any lifetime analysis. Start with individual drops,
then add scratch for proven batches. Skip that optimization if representative
flat layouts erase the win. Revisit classes if mixed-size editor sessions and
cross-thread handoffs show lower RSS or tail times after charging idle pages.
Repeat on Apple silicon before committing to allocator tuning.

## Reproduce

From [the throwaway prototype](replaced-state/), allow at least 6 GiB free
for the region baseline. The split runs took 37 and 26 seconds on this host.
The sanitizer run took 31 seconds.

```sh
python3 run.py image > /tmp/sugu-image.csv
python3 run.py rest > /tmp/sugu-rest.csv
python3 -B summarize.py /tmp/sugu-image.csv /tmp/sugu-rest.csv
python3 run.py sanitize
```

[Raw results](replaced-state/results.csv) came from one combined `python3 run.py`.
`python3 -B summarize.py` reads them by default. The separate rerun gave
identical gate deltas. All 52 metered C cases passed ASan and UBSan with
leak detection. Sanitizers see backing allocations, so they can miss a stale
slot inside a live page.

Linux amd64, KVM Ryzen 9 7950X, 24 virtual CPUs, 31 GiB RAM. Shared host,
one-minute load 4.56–5.86 during timed samples. Pinned to CPU 23. GCC 14.2
C11 `-O2`, glibc 2.41, [Rust](replaced-state/bench.rs) 1.97 `-O`,
[Go](replaced-state/bench.go) 1.26.5 with `GOMAXPROCS=1` and normal GC.
The [driver](replaced-state/run.py) rotates all six lanes once through
each position per case, one fresh process at a time, checking final checksums.
Monotonic clocks include timer cost, page faults and scheduling pauses.
Tiny differences near timer resolution carry little weight. Setup, final
checksum and teardown are outside the timed operations.

- `hwm_kib` takes the larger of Linux VmHWM and final `smaps_rollup` RSS
  (`rss_kib`), sampled before sorting or teardown. Kernel peak counters can
  miss brief spikes. Each process holds eight timing bytes per operation.
- `heap` is whole glibc arena plus mapped capacity or Go HeapSys less
  HeapReleased. `go_inuse` and `go_alloc` expose in-use spans and allocated
  bytes at the final sample. Their gap bounds span fragmentation.
  Go can still hold unreachable objects. No forced collection ran.
- `live` and `peak` count requested dynamic storage, including document
  tables and the full reserved log. `copied` counts explicit payload copies
  and rehashing, excluding initialization and descriptor moves. `drops`
  counts logical releases through the last operation, including batch
  resets. These counters come from separate C runs. Rust and Go rows carry
  the equivalent algorithmic counts, independent of actual GC or stack
  placement.
- C `backing` and `peak_backing` sum usable system block sizes, including
  region and pool capacity, excluding libc's own metadata and free caches.
  `slack` counts live allocation rounding. `dead` counts discarded slots
  trapped in the long-lived region. The remainder includes page overhead
  and reusable space. These figures cannot isolate external fragmentation
  inside libc.
