# Where does Sugu's extra cost sit?

**Mostly in attempts that work.** Across 99 pairs at medium effort, Haiku 5.5 spent $0.760
more in Sugu than in Rust. $0.631 of that was in 78 pairs where both programs passed. There
Sugu cost about 1.7 times as much. The direct costs of lookups and compile errors explain
little of it. We don't know what the rest is for.

We went back through saved runs on January 2, 2027, without new model calls: 396 Sugu
attempts from [round five](round-five.md), [effort](effort.md), the
[early draft](early-draft.md) and the [worked example](guide-example.md). All counts here
were chosen after seeing results. They can point somewhere, but they can't prove a cause.

## Attempts that never edit are a separate, small group

35 of the 52 failures never got beyond copying source files. All 35 come from six of the 33 tasks, and
every one ran into the limit of 60,000 output tokens. The reply that was cut off held half
of their tokens.

## The gap without them

We took the medium-effort pairs of round five and the effort run on the other 27 tasks.
Agents edited in all 81 pairs, and Sugu cost more in 26 of the 27 tasks. In 78 pairs both
programs passed. There Sugu cost **$1.509 and Rust $0.878, or 1.72 times as much**.

| Share of the extra $0.631 | Output | Input and cache |
| --- | ---: | ---: |
| Before the first edit | 37% | 19% |
| The reply with the first edit | −3% | 7% |
| After it | 19% | 22% |

Rust programs needed fewer rounds. In at least 69 of the 78 pairs the first edit in Rust was
already right, because nothing changed afterwards. In Sugu that was at least 30.

## What explains little of it

**A better reference.** Suppose the first lookup answered everything, so that every later
one before the first edit disappeared. Counting only the commands, the returned text and the
cache, and leaving the rest of the model's output unchanged, we estimate that this would save
4 to 6% of Sugu's spend at medium effort and 3.5% at low effort. We can't say how a better
answer would change the work after it.

**Fewer compile errors.** Replies that edit right after a compile error took 4.5% of Sugu's
spend in the effort run and 2.8% in the example run. That leaves out what an error changes
later on. The other runs didn't save the
compiler's messages. The most common mistakes were a missing `move`, in 29 of 198 attempts,
and a missing `&mut`, in 19.

Our comparisons of 66 pairs didn't reliably distinguish changes this small. Improvements like these
ship when they're good in themselves, without a claim about cost.

## What agents ask themselves

We had summaries of the model's thinking for four tasks, one session each in Sugu and
Rust. Both of us marked every reply up to the first edit, without seeing the other's marks.
Before that edit, we saw more questions about how to express something in the Sugu summaries
in all four pairs. Some Rust summaries were missing or said too little. Counting the reply
with the edit, and at most two questions per session, only one pair was a clear lead for
Sugu. Two were ties and one was uncertain. A summary shows that a question came up, not how
many tokens it took.

One question came up in all four Sugu sessions: **how do I write JSON?** The reference now has
[a section on it](../alpha.md#writing-json). A `json#encode` for declared types would cover
the whole output of only [8 of 31 tasks](https://github.com/mia-cx/sugu/issues/307#issuecomment-8297380814),
so we didn't build one.

The compiler's messages led to another change. Agents wrote `Some(_)` to ignore what a case
holds, and Sugu refused it. Now [it works](../alpha.md#matching-cases).

## Who did what

GPT-6.3 Astra found the six tasks and the gap on successful pairs, and corrected the
estimate for the reference. Claude Opus 5.6 checked those counts with a separate script,
split the cost around the first edit and grouped the errors. Costs are list prices.
