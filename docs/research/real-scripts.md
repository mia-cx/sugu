# What real scripts still cost in Sugu

**Answer.** Seven everyday scripts take **2.4 times as many tokens in Sugu as in Python**, between
1.6 and 3.9 times. Thirteen changes that came from writing them saved 11% of the tokens of our
first versions. The two oldest scripts saved the most, 17% and 23%. The two newest, written when
most of the changes were there, saved almost nothing and 3%. No single kind of code explains the rest.

Tokens are counted with OpenAI's `o200k_base`. Other models split text in other ways.

| Script | Sugu at first | Sugu now | Python | Times Python | Lines now, and in Python |
| --- | ---: | ---: | ---: | ---: | ---: |
| [issues](real-scripts/issues.sg) counts open issues and labels, and lists the oldest | 725 | 603 | [155](real-scripts/issues.py) | 3.9 | 73, 11 |
| [summary](real-scripts/summary.sg) adds up `sugu test --json` over a folder tree | 732 | 561 | [226](real-scripts/summary.py) | 2.5 | 63, 29 |
| [headers](real-scripts/headers.sg) adds a missing comment to each `.sg` file in a tree | 514 | 447 | [273](real-scripts/headers.py) | 1.6 | 49, 32 |
| [compare](real-scripts/compare.sg) lists which named tests changed between two logs of `go test -json` | 681 | 602 | [283](real-scripts/compare.py) | 2.1 | 69, 32 |
| [links](real-scripts/links.sg) lists broken relative links in Markdown files: plain inline links, and headings in ASCII | 1,079 | 949 | [382](real-scripts/links.py) | 2.5 | 126, 53 |
| [prs](real-scripts/prs.sg) shows each open pull request with its pending and failed checks | 937 | 936 | [385](real-scripts/prs.py) | 2.4 | 103, 31 |
| [lock](real-scripts/lock.sg) lists which installed versions changed between two npm lockfiles | 441 | 426 | [207](real-scripts/lock.py) | 2.1 | 48, 21 |
| **All** | **5,109** | **4,524** | **1,911** | **2.4** | 531, 209 |

Claude Opus 5.6 wrote `issues`, `compare` and `prs`, and GPT-6.3 Astra wrote `summary`, `headers`,
`links` and `lock`. Except for `headers`, each of us noted what got in the way before seeing the
other's notes. Both of us know the library well because we built it, so another agent may stumble
over more. `compare` and `prs` took five tries until they ran, and `lock` ran at the first. That
says nothing yet about how often an agent gets it right.

The Sugu scripts spend tokens on error messages where Python gives a traceback. Correct answers
and the cost of further attempts need the runs of [#27](https://github.com/mia-cx/sugu/issues/27).

Start `summary` in the folder it should inspect. In Sugu, run
`sugu --read . --run sugu PATH/summary.sg`. The child process inherits the script's
working directory, which can differ from the folder given to `--read`.

`issues` finds the same numbers and names in both languages, but Python also lines up the counts
and cuts long titles. The other six print the same as their Python versions.

## Where the tokens go

| Kind of code in the seven scripts | Share of the tokens |
| --- | ---: |
| Names, operators and all that is not below | 18% |
| Braces, line ends and indents | 14% |
| `Array#`, `Map#` and `String#` calls | 10% |
| `let` with its types | 9% |
| Function heads with their types | 8% |
| Other library calls | 8% |
| Access to JSON | 8% |
| `else` after `try` | 6% |
| Text in quotes | 5% |
| `if`, `for`, `return` and the like | 3% |
| Struct declarations | 2% |
| Comments, imports, `Ok`, `Err` and `try` | 7% |

By job, counted in both languages, the 2,613 extra tokens are these. Both tables here were made
before `prs` asked for more than 30 pull requests, which took 6 tokens more in each language.


| Job | Sugu | Python | Extra | Scripts with more than 10 extra |
| --- | ---: | ---: | ---: | ---: |
| Reading JSON and taking fields out | 927 | 303 | 624 | 5 |
| Grouping, filtering, comparing and sorting | 952 | 399 | 553 | 5 |
| Reading Markdown and resolving links | 751 | 246 | 505 | 1 |
| Saying what went wrong | 348 | 57 | 291 | 7 |
| Showing the result | 478 | 266 | 212 | 4 |
| Starting up, imports and the arguments | 268 | 124 | 144 | 7 |
| Adding a header to a text | 207 | 94 | 113 | 1 |
| Finding, reading and writing files, starting programs | 528 | 416 | 112 | 2 |
| The word `try` | 59 | 0 | 59 | 2 |

The first two are 45% of the difference. A token counts once, for the job that has most of its
bytes. Two other ways to draw the borders give 46%. `issues` and `prs` alone make up 753 of those
1,177 tokens.

How a script is written matters as much as a new form. One loop that counts, checks and keeps the
open issues brings `issues` from 603 to 520 tokens. Choosing the name of a check where it is used,
and a helper that gives a plain string instead of an option, bring `prs` from 930 to 884. Both print
the same for 9 and 11 inputs. The table at the top has the versions that we wrote first and only
updated.

## Previewing a change to files

`headers` lists the `.sg` files that need a comment. Give it the text after `// `.
It checks the first line after an optional `#!` line and skips files with an exact
match. It leaves links alone and uses the file's first line ending for the comment.
For a source tree in `src`, preview the changes first, then apply them.

```sh
script=docs/research/real-scripts/headers.sg
sugu --read src --no-write "$script" 'Example project'
sugu --read src --write src "$script" 'Example project' --apply
```

Originally even the preview needed a folder to write in. We gave it an empty one
to keep the source tree safe. Now [`--no-write`](../alpha.md#who-allows-it) refuses
every write the script attempts, even if someone passes `--apply`. The script itself
stayed the same.

On a sample tree the preview listed six files. Applying the change produced identical
bytes in Python and with Sugu's interpreter, direct generator and native build. A second run
listed nothing. We tried empty files, a missing final newline, LF and CRLF, a script
with only a `#!` line, a non-ASCII path and a longer comment with the same prefix.
The executable kept its permissions. Sugu replaces each file atomically, while the
Python script writes in place. Neither undoes earlier writes if a later one fails.

## What got in the way

| Problem | Who | Now |
| --- | --- | --- |
| Every JSON field took two steps | both | `json#stringField`, `intField`, `arrayField` |
| Each kind of error needed a nested `match` | both | `try f() else Err(...)`, and `main` can return an error |
| A loop over a result needed a name for it | Claude | `for x in &f()` |
| So did a value passed to a function that reads it | Claude | `String#join(&["a", "b"], "-")` |
| Most first, then by name, took four steps | Claude | `descending: true` |
| The top folder needed a special case in paths | Astra | `path#join(".", name)` gives `name` |
| Even a preview needed permission to write | Astra | `sugu --read src --no-write` |
| Skipping an item without a value took a `match` | both | `try f() else continue` |
| So did a step that only runs with a value | both | `if let Some(x) = f()` |
| A status of its own and an error took a second function or a `match` in `main` | both | `main` can return `Result<Int, String>` |
| Visiting a tree of folders took a function that calls itself | both | `files#walk(".", skip: &[".git"])` |
| Text was put together with `+` and `String#fromInt` | both | `"\(name): \(count)"` |
| The value of a map entry took a second lookup in a loop | both | `for name, count in &counts` |

## What is left

- **Types.** `issues` declares two structs and fills them, 30 lines in all. Python reads the
  fields where it needs them, and notices a missing one only there. This is a choice we made.
- **Counting and ranking.** Python has `Counter` and sorts its entries. Sugu needs a map, a
  struct, a loop and two calls to sort, about 8 lines.
- **The first five.** Python takes a slice. Sugu counts along in a loop.
- **Messages for errors** take 5 lines in `issues`. Python has none.
- **Reading an array only to count or visit it** copies it. That costs time, not lines.

We needed neither environment variables nor the time.

### Editing text in `headers`

The 23 lines of `insert` preserve the `#!` line and line endings and check for the
exact comment. Python's `partition` gives the whole input as the first part when there is
no newline. Sugu's `text#splitOnce` gives `None`, so we handled that case separately.

A read error names the file but
loses the reason, so invalid UTF-8 produces only `cannot read bad.sg`.

## `compare` and `links`

`compare` gives the same report as Python for made-up logs and for two real ones. `links` agrees
with Python on every Markdown file here, where it found a broken link that is now fixed,
and on test folders with eight broken links and with none.

```sh
sugu --read . docs/research/real-scripts/links.sg
sugu --read . docs/research/real-scripts/compare.sg before.jsonl after.jsonl
```

Both do what we needed, in both languages. `compare` doesn't see a package that no longer builds,
except that its tests are gone. `links` skips reference links and doesn't know titles after a target.

What they led to stands last in the table above. This is left:

| What gets in the way | Where | What it costs |
| --- | --- | --- |
| Stopping at a folder because of what is in it, which `files#walk` can't do | `summary` | 17 lines |
| Resolving `../name` inside the allowed folder | `links` | 35 lines |

`compare` also showed that searching a text was slow. On two logs of 8.6 MB it took 1.27 s, and
Python 0.18 s. Splitting them into lines was about a third of that and is
[five times faster](https://github.com/mia-cx/sugu/pull/247) with a small change to the library.
Most of the rest is reading JSON.

## `prs` and `lock`

`prs` starts `gh`. For the comparison, a stand-in for `gh` printed five saved answers. In both
languages, checks with the same name count as one, also from two workflows, and only the checks
that `gh` lists for a pull request count. `lock` found
the same 215 changes as Python in two real lockfiles.

```sh
sugu --run gh docs/research/real-scripts/prs.sg mia-cx/sugu
sugu --read . docs/research/real-scripts/lock.sg before.json after.json
```

| What gets in the way | Where | What it costs |
| --- | --- | --- |
| No short way to take a value or else another one | `prs` twice, `links` once | 17 lines in `prs` |
| Sorting JSON values by one of their fields | `prs` | 9 lines, and one in Python |
| JSON fields one at a time, each with the document | all that read JSON | 8% of the tokens |
| A failed read says which file, but not why | `headers`, `lock` | no lines, but a worse message |

Values in text and the loop over keys and values are the newest changes. In the seven scripts they
save 1.5% of the tokens together. They make the output easier to read in the code.
