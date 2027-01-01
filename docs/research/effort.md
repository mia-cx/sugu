# Does less effort help Sugu more than Rust?

**Undecided.** Haiku 5.5 spent about 20% less at low effort than at medium, in both languages. We
couldn't tell a difference between them, and Sugu completed two programs fewer. By the
[rule set before the run](../eval-plan.md#does-lower-effort-help-sugu-more-than-rust) we keep medium.

In [round five](round-five.md), eight Sugu agents used up their tokens before they edited a source file.
We wanted to know if the setting of the model caused that. On January 1, 2027, all
[33 public tasks](../../eval/practice/README.md) ran once at each effort in Sugu and in Rust, 132 attempts
for $2.40.

| | Sugu, medium | Sugu, low | Rust, medium | Rust, low |
| --- | ---: | ---: | ---: | ---: |
| Programs that passed every case, of 33 | 29 | 27 | 31 | 31 |
| Cents per complete program, failures included | 2.70 | 2.50 | 1.65 | 1.37 |
| Attempts that never edited a source file | 2 | 2 | 1 | 1 |

| Low divided by medium | Spend | 95% interval | Change in completion | 90% interval |
| --- | ---: | ---: | ---: | ---: |
| Sugu | 0.795 | 0.692 to 0.914 | −6.1 points | −16.3 to +4.2 |
| Rust | 0.777 | 0.709 to 0.851 | 0 | −7.4 to +7.4 |
| Sugu's change divided by Rust's | 1.024 | 0.872 to 1.202 | −6.1 points | −16.3 to +4.2 |

## What the errors show

This run was the first to save what each command printed.

- **Errors are common in Sugu, and quick to fix.** 28 of 66 Sugu attempts hit a compile error, and 10 of 66 in
  Rust. Most of Sugu's were about a missing `move`, `&mut` or `move struct`. At medium effort the replies right
  after those cost about 2% of what Sugu spent. At low effort one reply of 53,054 tokens followed such an
  error. We don't know what it was spent on.
- **One mix-up took three tries.** An agent wrote `json#Document` where Sugu needs `json::Document`, and the error
  didn't help. [#374](https://github.com/mia-cx/sugu/pull/374) changes that.
- **Our setup lost files.** Each command started with an empty `/tmp`, and at least 15 Sugu attempts and 6 in Rust
  looked for something they had saved there. [#373](https://github.com/mia-cx/sugu/pull/373) fixes
  it, so prices from later runs can't be compared with these.

## Sugu agents more often write two long replies

Afterwards we ran four tasks once more in both languages, with summaries of the model's thinking turned on.
GPT-6.3 Astra and Claude Opus 5.6 read them separately. On `005`, `014` and `027`, where Sugu agents had
written much more, they worked out a design, checked JSON and array operations, and then went back to the
code. Each Rust agent had one long reply. On `011`, where Sugu agents hadn't written more, neither language had
two. That suggested something we could count in the larger runs.

So we took all attempts at medium effort, from round five and this run. We counted output tokens through the
first reply that edits source, that reply included. Exact copies don't count as an edit, and without an edit
the whole attempt counts. A reply is long from 4,000 tokens.

| | Sugu | Rust | TypeScript | Python |
| --- | ---: | ---: | ---: | ---: |
| Attempts | 99 | 99 | 66 | 66 |
| With two or more long replies | 54 | 21 | 10 | 4 |
| Tokens in the first long reply, per attempt | 13,877 | 16,035 | 15,247 | 16,223 |
| Tokens in the later ones, per attempt | 9,844 | 2,374 | 1,741 | 309 |
| All tokens through the first edit, per attempt | 26,056 | 19,778 | 18,895 | 18,368 |

**The later ones differ by more than the whole gap.** In 52 of Sugu's 54 the agent opened Sugu's guide, reference or
library in between, and in 42 that was about JSON. That doesn't prove the lookup caused the second
long reply, and the count doesn't say what a reply contains. We also chose the 4,000 after seeing the pattern.

## What comes next

Sugu can read mixed JSON and change nested arrays in a few lines, but the guide for agents shows neither. We test
one short example of both in the guide, on the same tasks and with a rule set in advance.

## How it was measured

The run used commit [`40bb24a`](https://github.com/mia-cx/sugu/blob/40bb24a/eval/effort.py) and Sugu
`519548a`. Nothing was interrupted. GPT-6.3 Astra built the harness and Claude Opus 5.6 ran it. Astra
then calculated the result again from the raw requests, without using the harness, and graded all 132
programs a second time. Everything matched. [One row for each attempt](effort/runs.csv).
