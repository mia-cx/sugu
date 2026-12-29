# A referee for Night Market

We play a card game at our guest house that my grandmother made up, and every winter there is
an argument about who broke which rule. I want to type in the moves and get the scores, or be
told who made the first illegal move.

## The game

There are 36 cards: the numbers 1 to 9 in the colours R, G, B and Y, written like `R7`. Every
card exists once. Each player starts with some cards in hand, a few cards lie open in the
market, and the rest is a face-down deck. Players take turns in seating order, and a turn is
exactly one move:

- **`["buy", card, [cards]]`** Take a card from the market and pay with cards from your hand.
  The cards you pay must all have the same colour, but not the colour of the card you buy.
  Their numbers must add up to at least its number. You also mustn't overpay: if it would still
  be enough after leaving out any one of the cards, the payment is wrong. Paid cards are out of
  the game. Then the top card of the deck, if there is one, goes into the market.
- **`["lay", [cards]]`** Open a stall with cards from your hand. A stall is either a *family*,
  which is 3 or 4 cards with the same number, or a *street*, which is 3 or more cards of one
  colour whose numbers follow each other without a gap. It doesn't matter in which order the
  cards are named.
- **`["add", stall, [cards]]`** Add cards from your hand to a stall on the table, your own or
  somebody else's. With all the new cards on it, it must still be a proper stall. Stalls are
  numbered from 1 in the order they were opened.
- **`["draw"]`** Take the top card of the deck into your hand.
- **`["pass"]`** Do nothing. You may only do that when the deck is empty.

Laying and adding bring points at once: the numbers of the cards you put down, doubled if it's
a family. When you add to somebody else's stall, its owner also gets 5 points, however many
cards you add.

The game ends as soon as somebody has no cards left in hand, and that player gets 10 extra
points. It also ends when all players have passed one after the other, without any other move
in between. At the end, everybody loses the numbers of the cards still in their hand.

## Input

- `players`: 2 to 5 names in seating order. The first one starts.
- `hands`: the cards each player starts with, at least one each.
- `market` and `deck`: lists of cards. The first card in `deck` is the top. Cards that appear in
  none of these lists aren't in this game.
- `moves`: the moves in order, written as above. Lists of cards in a move are never empty. All
  cards in a move are real ones, but a player may name cards that they don't have, or one card
  twice.

## Output

If all moves are legal, `finished` says whether the game has ended, and `scores` has one entry
per player with `points`, the number of cards in hand as `left`, and `place`. If the game hasn't
ended yet, the cards in hand cost nothing so far.

The most points win. If two have the same points, the one with fewer cards left is ahead. If
that is the same too, they share the place, and the next place is left out: 1, 2, 2, 4. List
the players by place, and those who share one in seating order.

If there is an illegal move, answer only the first one, as `{"foul": {"move": 3, "player":
"Ana", "rule": "not in hand"}}`. Moves count from 1. If a move breaks several rules, name the one
that comes first here:

| `rule` | when |
| --- | --- |
| `"game over"` | the game had already ended. `player` is whose turn it would have been |
| `"not in the market"` | the card to buy isn't there |
| `"no such stall"` | there is no stall with that number |
| `"not in hand"` | the player doesn't have all the cards they want to pay or put down |
| `"wrong payment"` | the payment breaks a rule for paying |
| `"not a stall"` | the cards don't make a proper stall |
| `"deck is empty"` | there is nothing to draw |
| `"must draw"` | passing while there are cards in the deck |

## Examples

```json
{
  "players": ["Ana", "Ben"],
  "hands": {"Ana": ["R3", "R4", "G5", "B9"], "Ben": ["Y2", "G2", "B2", "Y8"]},
  "market": ["R5", "Y1"],
  "deck": ["G9"],
  "moves": [["buy", "R5", ["G5"]], ["lay", ["Y2", "B2", "G2"]], ["lay", ["R4", "R3", "R5"]]]
}
```

```json
{
  "finished": false,
  "scores": [
    {"player": "Ana", "points": 12, "left": 1, "place": 1},
    {"player": "Ben", "points": 12, "left": 1, "place": 1}
  ]
}
```

```json
{
  "players": ["Ana", "Ben"],
  "hands": {"Ana": ["R3", "R4", "R2", "R5"], "Ben": ["B4", "B1", "Y2"]},
  "market": ["G5"],
  "deck": ["G9"],
  "moves": [["lay", ["R2", "R3", "R4"]], ["buy", "G5", ["B4", "B1", "Y2"]]]
}
```

```json
{"foul": {"move": 2, "player": "Ben", "rule": "wrong payment"}}
```
