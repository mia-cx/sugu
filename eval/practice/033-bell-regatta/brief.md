# Bell Regatta

Something's wrong with the scorer for our rowing game. On the very
first stroke out of the boathouse it gave the second crew a lift from
the first crew's wake. They started level. They should have landed
on squares 1 and 2, like this.

```json
{"crews":2,"currents":[],"bells":[[2,3],[6,2]],"events":[["row",[1,2]]]}
```

```json
{"results":[{"land":[1,2],"bells":[[2,[0,3]]]}],"crews":[[1,0,[2,3,4]],[2,3,[1,3,4]]],"marker":2,"winners":[]}
```

We've seen odd moves on the practice screen too. Please fix both
and keep the rest of the table rules working.

## Race sheet

The JSON input describes one race. All numbers are whole.

- `crews` is the number of crews, 2 to 6. Seats run clockwise from
  1 through that number. All crew lists use this fixed seat order.
- `bells` lists 1 to 10 pairs `[square, coins]` in strictly increasing
  square order. Each square is from 1 to 60 and each purse holds
  1 to 30 coins. The last bell marks the finish, at square 5 or later.
- `currents` lists up to 20 pairs `[square, push]` in any order. The
  squares are distinct and strictly between 0 and the finish. A push
  is −3 to −1 or 1 to 3. A square can have a current and a bell.
- `events` lists up to 100 plays, each `["try", cards]` or
  `["row", cards]`. A cards list has 0 to 8 entries from 0 to 7.

Each crew starts on square 0 with no coins and one card of each value
from 1 through 4. The marker starts at seat 1.

## A round

Each crew chooses one card to spend or plays 0 to rest. A rest always
works, stays put even on a current, and restores that crew's full hand.
A spent card stays out of that hand until a rest.

All boats move together. For a crew playing a positive card, move
forward by its value. Add one square if **at the start of this round**
there was at least one boat exactly one square ahead that also played
a positive card this round. That's the whole wake bonus. A resting
crew neither gives nor gets one.

If the resulting square has a current, apply its push once. Stop there,
even on another current. Keep landings at or above 0 and allow them
to run past the finish. Boats can share a square.

Ring every unclaimed bell at or below the furthest landing after the
currents. Each rings only once in the race. For each of those bells,
split its coins equally among the crews tied for the furthest landing.
Give the leftover coins one apiece to those leaders clockwise starting
at the marker, including its seat if eligible. Start at the same marker
for each purse. Then advance the marker one seat clockwise, wrapping
to seat 1, even after an all-rest round or the final round.

The race ends that round if any landing reaches or passes the finish.
Most coins wins, with furthest final position breaking ties on coins.
Anyone can win, including a crew short of the finish. Crews still tied
share the win.

## What to return

Check each play in this order. The first problem gives the result for
that event and leaves everything alone.

1. `"over"` if the race has ended.
2. `"crew"` unless there's one choice per crew.
3. `"card"` if any choice is outside 0 through 4.
4. `"spent"` if anyone tries to use a card missing from their hand.

Both buttons give the same result for a legal play, a JSON object with
`land` listing the landings and `bells` listing only bells rung this
round in increasing square order. Give each as `[square, shares]`,
with a coin count per crew including zeros. **Try** just reports what
would happen. **Row** also carries it out.

Return a JSON object with `results` in event order, `crews` listing
`[position, coins, remaining cards in ascending order]` for each crew
at the end, `marker` giving its final seat and `winners` listing winning
seat numbers in increasing order. Until the race ends, `winners` is empty.

Here a trial leaves the cards, bell and marker ready for the real round.

```json
{"crews":2,"currents":[],"bells":[[4,1],[7,2]],"events":[["try",[4,4]],["row",[4,4]],["row",[4,4]],["row",[0,0]]]}
```

```json
{"results":[{"land":[4,4],"bells":[[4,[1,0]]]},{"land":[4,4],"bells":[[4,[1,0]]]},"spent",{"land":[4,4],"bells":[]}],"crews":[[4,1,[1,2,3,4]],[4,0,[1,2,3,4]]],"marker":1,"winners":[]}
```
