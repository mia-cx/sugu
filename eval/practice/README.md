# Practice tasks

Written by [these rules](../AUTHORING.md) for the [comparison of languages](../../docs/eval-plan.md).
Everyone may read them. `python3 eval/practice/check.py` checks them all, and
`python3 eval/practice/check.py 020 --solution DIR` tries a solution of your own.

Each task folder has a `solve.md`: how a fresh session on the other author's model did, working
from the brief and the starter alone, and what changed because of it.
Cases that were added later aren't in its counts. The same solutions pass those too.

## The spread

Each author wrote four of every kind and four of every size.

| | Small | Medium | Large |
| --- | --- | --- | --- |
| New | 3 | 3 | 2 |
| Change | 2 | 3 | 3 |
| Repair | 3 | 2 | 3 |

Every [area](../AUTHORING.md#the-mix) has two or three tasks, and each need below has three.

That is the first set, 001 to 024. Tasks 025 to 033 came later, one for every combination of kind and
size, to [compare two versions of Sugu](../../docs/eval-plan.md#did-the-three-changes-make-sugu-cheaper).
Their starters exist in all four languages, like those of the first set.

## The tasks

| Task | Author | Kind | Size | Area | Needs |
| --- | --- | --- | --- | --- | --- |
| [001-pickup-slate](001-pickup-slate/brief.md) | GPT-6.3 Astra | change | medium | 10 | shared-callers |
| [002-seed-tags](002-seed-tags/brief.md) | Claude Opus 5.6 | new | small | 2 | non-ascii-malformed |
| [003-spine-break](003-spine-break/brief.md) | GPT-6.3 Astra | repair | small | 1 | non-ascii-malformed |
| [004-kiln-gas](004-kiln-gas/brief.md) | Claude Opus 5.6 | change | large | 9 | shared-callers |
| [005-listening-booth](005-listening-booth/brief.md) | GPT-6.3 Astra | new | large | 9 | cancel-cleanup |
| [006-hive-ledger](006-hive-ledger/brief.md) | Claude Opus 5.6 | repair | medium | 5 | cancel-cleanup |
| [007-bolt-credit](007-bolt-credit/brief.md) | GPT-6.3 Astra | new | small | 4 |  |
| [008-print-room](008-print-room/brief.md) | Claude Opus 5.6 | new | large | 7 | slow-method-fails |
| [009-crate-cards](009-crate-cards/brief.md) | GPT-6.3 Astra | repair | large | 5 |  |
| [010-meter-swap](010-meter-swap/brief.md) | Claude Opus 5.6 | change | small | 4 |  |
| [011-rain-stamps](011-rain-stamps/brief.md) | GPT-6.3 Astra | change | small | 6 |  |
| [012-stencil-turn](012-stencil-turn/brief.md) | Claude Opus 5.6 | repair | small | 8 |  |
| [013-errata-slips](013-errata-slips/brief.md) | GPT-6.3 Astra | repair | medium | 1 |  |
| [014-night-market](014-night-market/brief.md) | Claude Opus 5.6 | new | medium | 6 |  |
| [015-tote-origin](015-tote-origin/brief.md) | GPT-6.3 Astra | new | medium | 3 | slow-method-fails |
| [016-chord-wrap](016-chord-wrap/brief.md) | Claude Opus 5.6 | change | medium | 1 |  |
| [017-foil-dies](017-foil-dies/brief.md) | GPT-6.3 Astra | change | large | 8 |  |
| [018-tag-field](018-tag-field/brief.md) | Claude Opus 5.6 | repair | large | 10 | non-ascii-malformed |
| [019-bell-strips](019-bell-strips/brief.md) | GPT-6.3 Astra | new | small | 2 |  |
| [020-scarf-window](020-scarf-window/brief.md) | Claude Opus 5.6 | new | medium | 8 | slow-method-fails |
| [021-dark-hours](021-dark-hours/brief.md) | GPT-6.3 Astra | change | medium | 4 | shared-callers |
| [022-seating-merge](022-seating-merge/brief.md) | Claude Opus 5.6 | change | large | 5 |  |
| [023-wash-bays](023-wash-bays/brief.md) | GPT-6.3 Astra | repair | large | 7 | cancel-cleanup |
| [024-honesty-box](024-honesty-box/brief.md) | Claude Opus 5.6 | repair | small | 3 |  |
| [025-island-launch](025-island-launch/brief.md) | GPT-6.3 Astra | new | small | 7 |  |
| [026-pellet-round](026-pellet-round/brief.md) | Claude Opus 5.6 | new | medium | 4 | cancel-cleanup |
| [027-reef-wall](027-reef-wall/brief.md) | GPT-6.3 Astra | new | large | 9 |  |
| [028-card-tray](028-card-tray/brief.md) | Claude Opus 5.6 | change | small | 10 | slow-method-fails |
| [029-proof-strip](029-proof-strip/brief.md) | GPT-6.3 Astra | change | medium | 1 | non-ascii-malformed |
| [030-hall-floor](030-hall-floor/brief.md) | Claude Opus 5.6 | change | large | 8 |  |
| [031-hide-count](031-hide-count/brief.md) | GPT-6.3 Astra | repair | small | 3 | shared-callers |
| [032-prop-sheet](032-prop-sheet/brief.md) | Claude Opus 5.6 | repair | medium | 2 |  |
| [033-bell-regatta](033-bell-regatta/brief.md) | GPT-6.3 Astra | repair | large | 6 |  |
