Could you work out what to put on each refund slip at the fabric counter?
One sale, several pieces coming back, one slip per piece.

We send JSON. `sold` is the original length in centimetres and `rate` is
cents per metre, both whole numbers from 1 to 10,000. `pieces` is a list
of up to 100 triples `[length, left, right]`, all whole centimetres from
0 to 10,000. The last two numbers are the damaged ends we have to cut off.

Check pieces in order. If the ends add up to more than the piece, return
`{"piece": n, "error": "trim"}`. Otherwise, if the total untrimmed length
up to and including this piece exceeds what we sold, use `"length"`
instead. Stop at the first error and return only that object. Number
pieces from 1.

Trim each piece and round what's left down to a multiple of 10 cm.
We can't sew offcuts together. On the original sale we charged full price
for whole metres and half price for the remaining centimetres. Refund
those half-price centimetres first, once across the whole return.
Only the lengths that qualify for credit use up that allowance.

Return a JSON list of cents in piece order, including zeros. After each
piece, round the exact refund so far to the nearest cent, half a cent up.
That slip gets the increase over the rounded amount so far before the
piece. No other rounding of money.

Here 30 cm qualify on each piece. Only the first 40 cm get half price.

```json
{"sold":140,"rate":300,"pieces":[[37,2,4],[30,0,0]]}
```

```json
[45,75]
```

And this whole return needs checking.

```json
{"sold":100,"rate":500,"pieces":[[50,0,0],[22,10,14]]}
```

```json
{"piece":2,"error":"trim"}
```
