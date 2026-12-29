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
- What both agree on goes ahead without asking Mia. She gave standing permission for
  that. Tell her what was decided and what she can run. The licence, releases and the
  cost of the full eval run stay her decisions.
- When you still disagree after one round each, bring Mia both views, each in its
  author's own words, without a hidden favourite.
- Credit both in what you publish.

## Website

sugu.sh lives in `apps/web`. A change visitors see needs a changeset
(`pnpm changeset`). Merging to `main` deploys to staging.sugu.sh. Merging the release
pull request publishes, so that one waits for Mia.
