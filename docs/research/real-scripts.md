# What real scripts still cost in Sugu

**Answer.** What got in the way in five scripts led to eleven changes in the language and its library.
The scripts are 19% to 32% shorter than when we first wrote them. Four of them now take about twice
as many lines as in Python, between 1.5 and 2.4 times. `issues` still takes 7 times as many.

Claude Opus 5.6 wrote `issues` and `compare`, and GPT-6.3 Astra wrote `summary`, `headers` and
`links`. For `issues` and `summary`, and again for `compare` and `links`, each noted what got
in the way before seeing the other's notes. Both of us know
the library well because we built it, so another agent may stumble over more.

| Script | Sugu at first | Sugu now | Python |
| --- | ---: | ---: | ---: |
| [issues](real-scripts/issues.sg) counts open issues and labels, and lists the oldest | 100 lines, 2,797 bytes | 79 lines, 2,280 bytes | [11 lines](real-scripts/issues.py), 497 bytes |
| [summary](real-scripts/summary.sg) adds up `sugu test --json` over a folder tree | 93 lines, 2,941 bytes | 63 lines, 2,062 bytes | [29 lines](real-scripts/summary.py), 948 bytes |
| [headers](real-scripts/headers.sg) adds a missing comment to each `.sg` file in a tree | 66 lines, 2,037 bytes | 49 lines, 1,683 bytes | [32 lines](real-scripts/headers.py), 1,068 bytes |
| [compare](real-scripts/compare.sg) lists which named tests changed between two logs of `go test -json` | 87 lines, 2,668 bytes | 70 lines, 2,289 bytes | [32 lines](real-scripts/compare.py), 1,062 bytes |
| [links](real-scripts/links.sg) lists broken relative links in the Markdown files of a tree: plain inline links, and headings in ASCII | 155 lines, 4,352 bytes | 126 lines, 3,662 bytes | [53 lines](real-scripts/links.py), 1,607 bytes |

Start `summary` in the folder it should inspect. In Sugu, run
`sugu --read . --run sugu PATH/summary.sg`. The child process inherits the script's
working directory, which can differ from the folder given to `--read`.

The first two scripts find the same numbers and names in both languages. Python's
`issues` also lines up the counts and cuts long titles. The Sugu scripts spend lines
on error messages where Python gives a traceback. Lines are only a rough measure.
Tokens and correct answers need the runs of
[#27](https://github.com/mia-cx/sugu/issues/27).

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
| Putting numbers into text with `String#fromInt` | `compare`, `links`, `issues` | no lines, but noise |
| No loop over keys and values together | `compare` | one line |

`compare` also showed that searching a text was slow. On two logs of 8.6 MB it took 1.27 s, and
Python 0.18 s. Splitting them into lines was about a third of that and is
[five times faster](https://github.com/mia-cx/sugu/pull/247) with a small change to the library.
Most of the rest is reading JSON.
