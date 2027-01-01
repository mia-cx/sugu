# Books for the pellet club

Our village buys wood pellets together. A tanker leaves the yard with one
load, blows pellets into one store after another, and everyone pays from
the credit they have with the club. The more a round carries, the cheaper
the tonne. I do the books by hand, and they go wrong every time a round is
called off halfway: money stays on hold for people who never got anything.
Please write something that does it properly.

It gets a JSON object:

- `yard`: kilograms of pellets at the yard, 0 to 1,000,000.
- `rates`: 1 to 10 pairs `[from, cents]`. `cents` is the price of a tonne
  (1,000 kg), 1 to 100,000. `from` is in kilograms, starts at 0 in the first
  pair, increases from pair to pair and is at most 500,000.
- `trip`: what one round costs in cents, 0 to 100,000.
- `accounts`: each house's credit in cents, −1,000,000 to 10,000,000. There
  are 1 to 50 houses.
- `events`: up to 200 of the events below, in the order they happened.

Names of houses and rounds are 1 to 20 lowercase letters. All numbers are
whole. You can rely on all of this.

**Prices.** A total weight has one rate: that of the last pair whose `from`
isn't above it. Every kilogram of the round costs that rate, including the
first ones. Work out each house's pellets separately and round to the
nearest cent, half a cent up.

**`["load", round, [[house, kg], …]]`** The tanker takes on exactly what was
ordered. There are 1 to 50 stops in driving order, all different houses that
have an account, each ordering 1 to 10,000 kg. The total ordered decides the
rate, and we put the price of each house's order on hold. The trip isn't
part of that. If the yard has less than the total, answer `"yard"`. Otherwise,
if any house has less free credit than its hold, answer `"credit"`. Free
credit is the credit minus everything on hold for that house, on all rounds.
If all is well, answer with the list of holds in cents, in driving order.

**`["drop", round, kg]`** The next stop gets 0 to 10,000 kg by the meter,
whatever it ordered. Zero means that nobody opened the hatch, and that stop
is over too. If no stops are left, answer `"no stop"`. Otherwise, if there
isn't that much on the tanker, answer `"tanker"`. If all is well, answer with
the kilograms still on the tanker.

**`["finish", round]`** If there are stops left, answer `"unfinished"`.
Otherwise everyone pays for what they got. This time the total *delivered*
decides the rate. The houses that got pellets also share the trip equally. If
that doesn't divide, the first of them in driving order pay one cent more
each until it adds up. If nobody got any, nobody pays the trip.

**`["call off", round]`** This is allowed at any point before the finish, even
before the first drop or after the last. Houses pay for what they got at the
rate their hold was worked out with, because it isn't their fault. The club
pays for the trip.

After a finish or a call off, whatever is still on the tanker goes back to
the yard, the round's holds are all gone and the round is over. Take the
bills off the credit. That may push it below zero, and then they owe us. The
answer is a list of `[house, cents]` in driving order, with every house that
got more than 0 kg, even if its bill is 0 cents.

Several rounds can be under way at once. Drop, finish and call off answer
`"no round"` before anything else if that round isn't under way. An event
answered with one of the quoted words changes nothing. A refused load can be
tried again under the same name, but once a load has worked, no later load
uses its name.

Return an object with `results`, one answer per event, then `yard`, the
kilograms there at the end, and `accounts`, with `[credit, on hold]` for every
house.

Here less was delivered than ordered, so the tonne got dearer:

```json
{
  "yard": 9000,
  "rates": [[0, 36000], [3000, 33000]],
  "trip": 4000,
  "accounts": {"mill": 90000, "forge": 50000},
  "events": [
    ["load", "north", [["mill", 2000], ["forge", 1500]]],
    ["drop", "north", 1900],
    ["finish", "north"],
    ["drop", "north", 1000],
    ["finish", "north"]
  ]
}
```

```json
{
  "results": [[66000, 49500], 1600, "unfinished", 600, [["mill", 70400], ["forge", 38000]]],
  "yard": 6100,
  "accounts": {"mill": [19600, 0], "forge": [12000, 0]}
}
```

And here the forge can't order again until the first round is called off:

```json
{
  "yard": 5000,
  "rates": [[0, 40000]],
  "trip": 2500,
  "accounts": {"mill": 60000, "forge": 50000},
  "events": [
    ["load", "north", [["mill", 1000], ["forge", 1000]]],
    ["drop", "north", 800],
    ["load", "south", [["forge", 500]]],
    ["call off", "north"],
    ["load", "south", [["forge", 500]]]
  ]
}
```

```json
{
  "results": [[40000, 40000], 1200, "credit", [["mill", 32000]], [20000]],
  "yard": 3700,
  "accounts": {"mill": [28000, 0], "forge": [50000, 20000]}
}
```
