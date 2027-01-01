We take campers across to the island in a launch. Everyone's already
in line with a numbered ticket for their whole party. The crew need
to know which crossing to call each ticket for.

We send a JSON object with two lists, either of which can be empty.

- `parties` gives the number of people on each ticket in queue order,
  starting with ticket 1. Up to 100 tickets, whole numbers from −10 to
  30. Only 1 through 12 are valid party sizes. Ignore invalid tickets
  throughout boarding.
- `seats` gives the seats available to campers on each crossing in
  sailing order, starting with crossing 1. Up to 50 crossings, whole
  numbers from 0 to 12. Even a crossing with no seats has a number.

For each crossing start at the front of the remaining queue. Take the
first party that fits in the seats left, then keep filling the boat
the same way. Parties stay together. Everyone left behind keeps their
place. Spare seats go unused when the boat leaves.

There's one limit on filling gaps. Each waiting party can let **two
other parties** go ahead of them in total across all crossings. Each
time a party boards, it counts once against every party still waiting
ahead of it, regardless of how many people just boarded. Looking past
a ticket costs nothing. Once a party has let two others through, nobody
behind it can board until it boards. Anyone ahead of it can still go.

Return a JSON list in original ticket order. Give the crossing number
for each party that boarded, 0 for each valid party still waiting at
the end and −1 for each invalid ticket.

Ticket 3 can use the two seats left on the first crossing.

```json
{"parties":[3,4,2,1],"seats":[5,5]}
```

```json
[1,2,1,2]
```

Here ticket 1 has already let tickets 3 and 4 through. The launch
leaves with a spare seat even though ticket 5 would fit.

```json
{"parties":[5,0,1,1,1],"seats":[3,6]}
```

```json
[2,-1,1,1,2]
```
