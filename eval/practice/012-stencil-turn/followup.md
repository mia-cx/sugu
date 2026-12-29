Two things we need for the next job.

**Pillars.** With `"round": true` the wall is the outside of a pillar, so its last column
touches its first. A stencil that goes over the left or right edge carries on at the other side,
if need be more than once around. The top and bottom edges still end the wall. Without `round`,
or with `false`, a wall is flat as before.

**Wet paint.** With `"dry": 3`, paint stays wet for the next 3 stamps in the list, and it is
dry for the one after those. Refused stamps count too. A stamp with a hole over wet paint of
a **different** colour smudges it, so refuse that stamp. Over wet paint of its own colour it may
paint, and that square is then wet afresh. What was on the wall at the start is dry. Without
`dry`, or with 0, paint dries at once.

A stamp that is refused paints nothing, for whichever reason, and goes in the same `refused`
list.
