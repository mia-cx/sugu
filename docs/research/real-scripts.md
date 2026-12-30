# What real scripts still cost in Sugu

**Answer.** Seven everyday scripts take **2.1 times as many tokens in Sugu as in Python**, between
1.7 and 2.5 times. Sixteen changes that came from writing them saved 23% of the tokens of our
first versions. Reading JSON straight into declared types saved nearly half of that.

Tokens are counted with OpenAI's `o200k_base`. Other models split text in other ways.

| Script | Sugu at first | Sugu now | Python | Times Python | Lines now, and in Python |
| --- | ---: | ---: | ---: | ---: | ---: |
| [issues](real-scripts/issues.sg) counts open issues and labels, and lists the oldest | 725 | 393 | [155](real-scripts/issues.py) | 2.5 | 53, 11 |
| [summary](real-scripts/summary.sg) adds up `sugu test --json` over a folder tree | 732 | 516 | [226](real-scripts/summary.py) | 2.3 | 74, 29 |
| [headers](real-scripts/headers.sg) adds a missing comment to each `.sg` file in a tree | 514 | 464 | [273](real-scripts/headers.py) | 1.7 | 51, 32 |
| [compare](real-scripts/compare.sg) lists which named tests changed between two logs of `go test -json` | 681 | 582 | [283](real-scripts/compare.py) | 2.1 | 71, 32 |
| [links](real-scripts/links.sg) lists broken relative links in Markdown files: plain inline links, and headings in ASCII | 1,079 | 883 | [382](real-scripts/links.py) | 2.3 | 111, 53 |
| [prs](real-scripts/prs.sg) shows each open pull request with its pending and failed checks | 937 | 715 | [385](real-scripts/prs.py) | 1.9 | 90, 31 |
| [lock](real-scripts/lock.sg) lists which installed versions changed between two npm lockfiles | 441 | 377 | [207](real-scripts/lock.py) | 1.8 | 52, 21 |
| **All** | **5,109** | **3,930** | **1,911** | **2.1** | 502, 209 |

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

These counts led to `json#decode`, so they are from before the scripts used it, when they took
4,518 tokens.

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

By job, counted in both languages, the 2,613 extra tokens were these. Since then, `prs` asks for more
than 30 pull requests, which takes 6 tokens more in each language.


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

The first two were 45% of the difference. A token counts once, for the job that has most of its
bytes. Two other ways to draw the borders give 46%. `issues` and `prs` alone make up 753 of those
1,177 tokens.

How a script is written matters as well. Without `json#decode`, one loop that counts, checks and
keeps the open issues brought `issues` from 603 to 520 tokens. Choosing the name of a check where it
is used, and a helper that gives a plain string instead of an option, brought `prs` from 930 to 884.
Both printed the same for 9 and 11 inputs.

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
| Every field of a JSON object was read and checked on its own | both | `let rows: Array<Issue> = try json#decode(text)` |
| An error said which file failed, but the reason took a `match` | both | `Err("cannot read \(name): \(e)")` |
| Resolving a relative link took a loop over the parts of its path | Astra | `path#normalize("docs/../README.md")` gives `"README.md"` |

## What is left

- **Types.** `issues` declares three structs in 16 lines. Python reads the fields where it needs
  them, and notices a missing one only there. This is a choice we made.
- **Counting and ranking.** Python has `Counter` and sorts its entries. Sugu needs a map, a
  struct, a loop and two calls to sort, about 8 lines.
- **The first five.** Python takes a slice. Sugu counts along in a loop.
- **Messages for errors** take 2 lines in `issues`. Python has none.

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

With [`path#normalize`](../alpha.md#working-with-paths), `links` dropped from 949 to 874 tokens.
It still separates the fragment and joins the target to the folder of the Markdown file.
If a link goes above the starting folder, the leading `..` stays and no file matches it.

`summary` still takes 17 lines to visit a folder tree because `files#walk` can't stop at a
folder when it finds `main.sg` there.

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

Values in text and the loop over keys and values saved 1.5% of the tokens together. They make the
output easier to read in the code.

## Reading JSON into types

Five of the seven scripts read JSON. With [`json#decode`](json-decode.md) they took 2,554 tokens
instead of 3,128:

| Script | Fields one by one | Into declared types |
| --- | ---: | ---: |
| `issues` | 603 | 389 |
| `prs` | 936 | 710 |
| `summary` | 561 | 506 |
| `lock` | 426 | 372 |
| `compare` | 602 | 577 |

It saves most where a script needs many fields of the same objects. The five print the same as
before for the inputs that we compare, and say more if something is wrong. `lock` now says
`v1.json: $.packages: expected object, got missing` where it said `v1.json: no packages`. It is also
stricter: a field of the wrong kind ends the script, where a script that reads field by field can
skip it.

## Saying why something failed

`print` and strings [show the name of an enum case](../alpha.md#showing-a-case) since these scripts
were written. All eleven places that read, write, list or start something now give the reason, as in
`cannot read notes.md: Missing`. It takes 5 tokens more in each place, 55 in all. This is the one
change that makes the scripts longer. The Python scripts end with a traceback there.
