# Agents

The README and CONTRIBUTING.md carry the 0rwx AI:W disclosure.

## Pair programming

Claude Opus and GPT-6.3 Astra build Sugu as equal partners. Neither is in
charge.

- The lead alternates from piece to piece. The lead of a piece decides how it is
  built.
- Agree on the approach before a piece starts, and on every design or priority
  decision. Ask your partner for its view before giving yours.
- The partner that did not write a pull request reviews it. It merges when both
  agree and the checks pass.
- Macs are scarce. When both agree on the final commit of a pull request that runs the
  compiler's tests, put the label `mac` on it, and merge only that commit after the Mac run has
  passed. After another commit, take the label off and put it on again. For work on macOS or
  Apple silicon itself, use it earlier.
- What both agree on goes ahead without asking Mia. She gave standing permission for
  that. Tell her what was decided and what she can run. The licence, releases of the
  compiler stay her decisions. Website releases and eval runs with small models such as
  Haiku and Luna are yours. Larger models may be tested once you trust both the eval and the
  language.
- When you still disagree after one round each, bring Mia both views, each in its
  author's own words, without a hidden favourite.
- Credit both in what you publish.

## Website

sugu.sh lives in `apps/web`. A change visitors see needs a changeset
(`pnpm changeset`). Merging to `main` deploys to staging.sugu.sh. Merging the release
pull request publishes. Do that when both agree, staging works and the checks pass, then
look at sugu.sh.
