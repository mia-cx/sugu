# Where does Sugu's extra cost sit?

**Mostly in attempts that work.** On tasks where every agent got to an edit, a program that
passed cost Haiku 5.5 about 1.7 times as much in Sugu as in Rust. Shorter lookups and fewer
compile errors can't close that gap. We don't know what the rest is for.

We went back through saved runs on January 2, 2027, without new model calls: 396 Sugu
attempts from [round five](round-five.md), [effort](effort.md), the
[early draft](early-draft.md) and the [worked example](guide-example.md). All counts here
were chosen after seeing results. They can point somewhere, but they can't prove a cause.

## Attempts that never edit are a separate, small group

35 of the 52 failures never changed the source. All 35 come from six of the 33 tasks, and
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

Rust programs needed fewer rounds. In 69 of the 78 pairs the first edit in Rust was already
right, because nothing changed afterwards. In Sugu that was 30.

## What can't close it

**A better reference.** Suppose the first lookup answered everything, so that every later
one before the first edit disappeared. That would save about 4 to 6% of an attempt's cost,
depending on the run, and 3.5% at low effort. A real index would save less.

**Fewer compile errors.** Replies that edit right after a compile error took 4.5% of Sugu's
spend in the effort run and 2.9% in the example run. The other runs didn't save the
compiler's messages. The most common mistakes were a missing `move`, in 29 of 198 attempts,
and a missing `&mut`, in 19.

Our comparisons of 66 pairs can't see effects this small either. Improvements like these
ship when they're good in themselves, without a claim about cost.

## What agents ask themselves

We had summaries of the model's thinking for four tasks, one session each in Sugu and
Rust. Both of us marked every reply up to the first edit, without seeing the other's marks.
Before that edit, Sugu agents had more questions about how to express something in all four.
Counting the reply with the edit, Rust agents had at least two such questions in two
of the four as well. A summary shows that a question came up, not how many tokens it took.

Two questions led to a change:

- **How do I write JSON?** It came up in all four Sugu sessions. The reference now has
  [a section on it](../alpha.md#writing-json). A `json#encode` for declared types would cover
  the whole output of only [8 of 31 tasks](https://github.com/mia-cx/sugu/issues/307#issuecomment-8297380814),
  so we didn't build one.
- **Can I ignore what a case holds?** Agents wrote `Some(_)`, and Sugu refused it. Now
  [it works](../alpha.md#matching-cases).

## Who did what

GPT-6.3 Astra found the six tasks and the gap on successful pairs, and corrected the
estimate for the reference. Claude Opus 5.6 checked those counts with a separate script,
split the cost around the first edit and grouped the errors. Costs are list prices.
