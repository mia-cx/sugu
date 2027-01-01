Our volunteers type up old index cards. The program you're
getting keeps their place in the tray. When a card is finished they tick it
off, but it stays in the tray with a mark on it, and by now people press the
down key through hundreds of finished cards to reach the next open one.
Please make ticked cards **disappear from the tray**.

It gets a JSON object:

- `cards`: how many cards there are, 1 to 1,000,000. They are numbered from 1.
- `done`: the numbers of the cards ticked in earlier sessions, each once, in
  any order. Can be empty, can be all of them.
- `keys`: up to 500,000 of the commands below, in order.

You can rely on that. One card at most has the focus. A session starts on the
lowest card that's still in the tray.

- `["down"]` and `["up"]` go to the nearest card still in the tray with a
  higher or lower number. If there is none, the focus stays where it is.
- `["first"]` and `["last"]` go to the lowest and highest card still in the
  tray.
- `["click", n]` goes to card `n`, from 1 to `cards`. Links in old mails can
  point to a card that's gone. Then nothing happens.
- `["tick"]` finishes the card with the focus and takes it out of the tray. The
  focus goes to where `down` would have gone. If there is no higher card, it
  goes to where `up` would have gone.
- `["read"]` reads out the number of the card with the focus, or 0 if the tray
  is empty.

Once the tray is empty, only `read` still does anything. Up to now a second
tick took the mark off again. That's no longer needed, because nobody can
reach a ticked card.

Return an object with `read`, everything that was read out in order, and
`done`, how many cards are ticked at the end, the earlier ones included.

The county archive wants it too, with 1,000,000 cards, nearly all of them
ticked, and people hold down the arrow keys. Even the largest session has to be
through within **3 seconds**, not counting the time to read the input.

```json
{
  "cards": 6,
  "done": [3, 1],
  "keys": [["read"], ["down"], ["read"], ["tick"], ["read"], ["up"], ["read"]]
}
```

```json
{"read": [2, 4, 5, 2], "done": 3}
```

At the end of the tray the focus goes back up:

```json
{
  "cards": 3,
  "done": [],
  "keys": [["last"], ["tick"], ["read"], ["click", 3], ["read"], ["tick"], ["tick"], ["read"]]
}
```

```json
{"read": [2, 2, 0], "done": 3}
```
