# Attack the compiler

```sh
python3 fuzz/fuzz.py                      # everything, for 30 seconds
python3 fuzz/fuzz.py rules --seconds 300  # one kind, for longer
python3 fuzz/fuzz.py rules --seed 1234    # a failure again
```

Builds a compiler that also stops at overflows and wrong assumptions, feeds it random
programs and exits with 1 when it does something wrong. A failure names its kind and
seed, and shows the program.

| Kind | What it does | What must hold |
| --- | --- | --- |
| [source](source.py) | Damages the example and test programs, adds odd bytes, and nests things up to 100,000 levels deep. | Each command ends in time with a result or an ordinary error. `check --json` is always valid. Formatting never changes the verdict, and formatting twice changes nothing. |
| [rules](rules.py) | Writes programs with nested structs, enums, arrays, maps, borrows, moves, loops and calls. | Sugu refuses exactly the programs that break a rule by a separate model of [docs/alpha.md](../docs/alpha.md). The others print what the model says, interpreted and natively, and a native program that ends normally has freed everything it allocated. |
| [packages](packages.py) | Edits a package of five files that use each other's functions and types. | A check that remembers earlier ones says what a fresh one says. A program built from the cache prints what the interpreter prints. |

[direct.py](direct.py) stands on its own. It compares the direct generator with the
interpreter, and runs on Apple silicon too.

[decode.py](decode.py) stands on its own, too. It decodes random JSON documents into random
types and compares every value, or the place and reason of the error, with a model of the
[rules](../docs/research/json-decode.md). The model was written before the decoder.

Only Sugu, the C compiler and the programs they make are started, each with a limit on
time, memory and the size of files, in a temporary folder that is removed afterwards. It
needs Python 3.11 or newer on Linux, and Cargo.

**When the language changes,** extend the model in `rules.py` from the documentation, before
looking at how the compiler does it. If model and compiler disagree, one of three is wrong:
the model, the compiler or the documentation.
