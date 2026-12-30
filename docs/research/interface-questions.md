# What an agent can learn from a module interface

The interfaces of `std::files`, `std::process` and `std::json` answer **all ten questions**
below in 1,677 tokens. Before `sugu interface` showed the comments on fields and enum
cases, they answered three in 1,282 tokens. The full [alpha reference](../alpha.md)
already answered all ten in 28,543 tokens.

We chose questions about these declarations to check what the comments add. We counted
an answer only if the text states it. For example, the name `NotText` alone doesn't say
which encoding is required. This measures what a reader can find. How often an agent
finds it and gets an edit right on the first try is a [separate question](https://github.com/mia-cx/sugu/issues/27).

| Declaration | Question | Answer | Where the answer came from |
| --- | --- | --- | --- |
| files::ReadError | Which case means invalid UTF-8? | `NotText` | Case comment |
| files::ListError | What causes `BadName`? | A name is invalid UTF-8 or over 255 bytes | Case comment |
| files::WriteError | Which operation alone returns `AlreadyExists`? | `create` | Case comment |
| files::Kind | Do `read` and `list` follow a `Link`? | Neither does | Case comment |
| process::Output | What status does signal 9 give? | −9 | Field comment |
| process::RunError | When does `TooLarge` occur and what happens to the child? | Combined output exceeds 16,777,216 bytes and the child is killed | Case comment |
| files::Entry | How much of the path is in `name`? | Only the last part | Already in the interface |
| files#walk | Do folders come before their contents? | Yes | Already in the interface |
| json::Error | What does `at` count and from where? | Bytes from zero | Already in the interface |
| files::ReadError | What if a file is both oversized and invalid UTF-8? | `TooLarge` wins | Added to the case comment after the first count |

## What if the reader knows the name?

For ten independent lookups, reading the relevant module each time costs 6,789 tokens.
Reading only the named declaration costs 879 and answers the same questions. If each
lookup starts by reading that module with `--no-docs` to find the name, the cost rises
to 3,119. When the reader can reuse earlier answers, reading the three full modules
once costs less than that. Before adding a command to select one declaration, measure
how often an agent knows the name and how much it rereads.

## How we counted

We used `o200k_base` on each complete output, including its final newline. The baseline
was [fb05dff](https://github.com/mia-cx/sugu/tree/fb05dff5ab0baa5f2291df57a9bb77aa139e650a).
For each question we also took just the declaration from the output, including its
comments and final newline, leaving out the module heading. These are output tokens
only. We didn't charge for a command, prompt or reply.

| Command | Before | With existing comments | With the new sentence on `TooLarge` |
| --- | ---: | ---: | ---: |
| `sugu interface std::files` | 508 | 792 | 800 |
| `sugu interface std::process` | 209 | 312 | 312 |
| `sugu interface std::json` | 565 | 565 | 565 |
| **Three modules once** | **1,282** | **1,669** | **1,677** |
| `sugu interface std` | 2,216 | 2,603 | 2,611 |
| `sugu interface --no-docs std` | 934 | 934 | 934 |

Claude Opus 5.6 and GPT-6.3 Astra chose the comparisons. GPT-6.3 Astra ran them.
