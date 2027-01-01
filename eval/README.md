# Agent token-cost evals

Measure what it costs an agent to write and change the same code in Sugu and other
languages, as [agent authoring](../docs/agent-authoring.md) defines it: tokens per correct
change, including the language reference, compiler messages and repairs.

Results so far: [which language choices save agents tokens](../docs/research/agent-tokens.md),
[what the library and a shorter guide saved](../docs/research/agent-tokens-2.md),
[whether an even shorter guide pays](../docs/research/guide-length.md)
and [whether building programs can tell languages apart](../docs/research/build-pilot.md).

| Eval | What the agent does | Languages |
| --- | --- | --- |
| `run.py` | Writes one of ten [small programs](tasks/) that print fixed output | Sugu, Lua, Rust, TypeScript |
| `edits.py` | Makes one of six [changes](edits/tasks/) to a project of several modules | Sugu, Rust, TypeScript |
| `pilot.py` | Makes one of four [small changes](today/tasks/) with the real compiler | Two versions of Sugu, Rust, TypeScript |
| `scripts.py` | Writes one of five [scripts](today/scripts/) and the command that runs it | Sugu, with different guides |
| `compare.py` | Builds, changes or repairs a [practice program](practice/) with a shell, and makes a later change | Sugu, Rust, TypeScript, Python |

In `run.py` the agent sees compiler errors and the first wrong output line. In `edits.py`
it sees compiler errors only. A hidden check runs once, after the project compiles.

Sugu's multi-module code is checked and run by [`modules/`](modules/), which adds an
interpreter to the [module-interface prototype](../docs/research/module-interface.md).
[`reference/`](reference/) holds the language reference the agents get, and
[`variants.py`](variants.py) the syntax variations.

## Set up

Needs Linux with unprivileged user namespaces and a systemd user session, which limits the
memory of each command (`systemd-run --user --scope true` must work), Rust, Python 3 and Node 24. Put a link to
each toolchain in `~/.cache/sugu-eval/tools`, or in the folder `SUGU_EVAL_TOOLS` names:

| Link | Points to |
| --- | --- |
| `rust` | the folder `rustc --print sysroot` prints |
| `node` | the Node folder that contains `bin/node` |
| `typescript` | `node_modules/typescript`, version 5.9.3 |
| `lua` | a folder with a `lua` 5.4 binary |
| `sugu` | an empty folder; the evals build into it |
| `compare` | [`compare/`](compare/) in this checkout, for `compare.py` as are the next three |
| `types` | `node_modules/@types`, with `@types/node` 24.19.5 |
| `crates` | the `.rlib` and `.so` files that `cargo build --release` leaves in `target/release/deps` for a crate with `serde` 1.0.230 (`derive`) and `serde_json` 1.0.145 (`preserve_order`) |
| `docs` | a folder with `alpha.md` and `cookbook.md` of the Sugu version that is measured |

Everything a model writes runs in [`sandbox.sh`](sandbox.sh): no network, no environment,
and no files except the system's `/usr`, these toolchains and a temporary folder.

## Run

```sh
python3 eval/run.py --self-test       # reference solutions pass; no API calls
python3 eval/edits.py --self-test     # solutions pass, start states fail, variations agree
python3 eval/edits.py --show --tasks fix-undo     # print the prompts

export ANTHROPIC_API_KEY=...          # or ANTHROPIC_AUTH_TOKEN, with ANTHROPIC_BASE_URL
python3 eval/run.py --model claude-haiku-5-5
python3 eval/edits.py --model claude-haiku-5-5 --contexts interfaces,source --trials 2
python3 eval/edits.py --langs sugu --contexts interfaces --variants dot-calls,named

python3 eval/report.py collect runs.csv     # one row of numbers per run
python3 eval/report.py tables runs.csv
python3 eval/report.py syntax               # length of the same code; counts tokens only
```

`pilot.py` and `scripts.py` need the compilers they compare as `sugu-COMMIT` in the folder that
the link `sugu` points to. Build each with `cargo build --release` at that commit.

For the [paired Sugu comparison](../docs/eval-plan.md#paired-runs), put both release builds
in `sugu/` as `sugu-560dec1` and `sugu-1c09b89`. The harness reads the reference files from
the two Git commits and checks each compiler's guide. From `eval/`, run these offline.

```sh
python3 -m unittest test_compare
python3 compare.py --versions --show
python3 compare.py --versions --self-test
```

By default this needs all nine new practice families. To check a starter on both builds
as soon as it's ready, add `--tasks 001-pickup-slate` with its folder name instead.
For the paid run, set `LIMIT` to Haiku's count in `results/ledger.json` plus 3,000 and run
`python3 compare.py --versions --max-dollars 3 --max-requests "$LIMIT"`. Keep the setup
and journal beside the results. Use `python3 compare.py --resume FILE` after an interruption
and `python3 compare.py --report FILE` on the latest file for the decision.

For the [early draft experiment](../docs/eval-plan.md#does-an-early-working-draft-save-work),
also install `sugu/sugu-d4dd7f3` built with `cargo build --release --locked` on Linux
amd64 with Rust 1.97.0. From `eval/` these checks need no model calls.

```sh
python3 -m unittest test_compare
python3 calibrate_draft.py
python3 compare.py --early-draft --show --tasks 003-spine-break
python3 compare.py --early-draft --self-test
```

Set `LIMIT` to Haiku's existing request count plus 6,000. Run
`python3 compare.py --early-draft --max-dollars 6 --max-requests "$LIMIT"`.
Keep the setup and journal with the results and use the same resume and report
commands as above.

For the [worked example](../docs/eval-plan.md#does-a-worked-example-save-work),
use the round-five build below. From `eval/`, check the prompts and starting
programs without making model calls.

```sh
python3 -m unittest test_compare
python3 compare.py --guide-example --show --tasks 003-spine-break
python3 compare.py --guide-example --self-test
```

Set `LIMIT` to Haiku's existing request count plus 6,000. Run
`python3 compare.py --guide-example --max-dollars 6 --max-requests "$LIMIT"`.
Keep the setup and journal with the results. Use the same resume and report
commands as above.

For [round five](../docs/eval-plan.md#round-five), install `sugu/sugu-519548a`
from commit `519548a` with `cargo build --release --locked` on Linux amd64 with
Rust 1.97.0. The harness checks the compiler's checksum and guide and gets its
reference files from Git. From `eval/` these checks make no model calls.

```sh
python3 -m unittest test_compare
python3 forecast.py --self-test
python3 compare.py --round-five --show --tasks 003-spine-break
python3 compare.py --round-five --self-test
```

Set `LIMIT` to Haiku's request count in `results/ledger.json` plus 22,000.
Run `python3 compare.py --round-five --max-dollars 15 --max-requests "$LIMIT"`.
It checks all 88 starters before the first request. Keep the setup and request
journal beside each file. After an interruption use `python3 compare.py --resume FILE`.
Give only the newest file to `python3 compare.py --report FILE` for the detailed
scores and `python3 round_five.py FILE` for the price comparison and forecast.

The [effort comparison](../docs/eval-plan.md#does-lower-effort-help-sugu-more-than-rust)
uses the same tools and compiler as round five. From `eval/`, run these offline.

```sh
python3 -m unittest test_compare
python3 compare.py --compare-effort --show --tasks 003-spine-break
python3 compare.py --compare-effort --self-test
```

For the paid run, set `LIMIT` to Haiku's count in `results/ledger.json` plus 6,000.
Run `python3 compare.py --compare-effort --max-dollars 4 --max-requests "$LIMIT"`.
Keep the setup and request journal with the results. Use `python3 compare.py --resume FILE`
after an interruption and `python3 compare.py --report FILE` on the latest file.

For [round four](../docs/eval-plan.md#round-four), put the compiler in `sugu/sugu-560dec1`
under the tools folder, with matching reference files in `docs`. Run these checks offline.

```sh
cd eval
python3 -m unittest test_compare
python3 forecast.py --self-test
python3 compare.py --self-test
```

For the paid run, set `LIMIT` to Haiku's existing request count in `results/ledger.json`
plus 16,000. Run `python3 compare.py --trials 2 --paired --max-dollars 10 --max-requests "$LIMIT"`.
If interrupted, keep the setup and request journal next to the results file and run
`python3 compare.py --resume FILE`. It writes a new file that includes every earlier
whole block. Use the latest file alone with `python3 compare.py --report FILE` and
`python3 forecast.py FILE` for the scores and the decision about a blind run.

`measure.py` takes the finished programs of `compare.py` and measures their speed, memory and
compile time, without a model.

Raw replies go to `eval/results/`, which Git ignores. `results/ledger.json` counts
requests, and each model stops at 300. Delete it to start a new budget.

When you change a reference file, update its size in `report.py`.

## Add a task

- **Program:** `tasks/<name>/` with `task.md`, `expected.txt` and `solution.{sg,lua,rs,ts}`.
- **Change:** `edits/tasks/<name>/` with `task.json`, `task.md` and a folder per language:
  `start.edits` breaks the [base project](edits/base/), `solution.edits` solves the task,
  and `check` prints results. Write `expected.txt` with `--self-test --write-expected`.

Then run the self-test, and commit the check before a model sees the task.
